# pai-bff and the web UI

`pai-bff` (package and binary `pai-bff`, over `pai-core`) is the backend-for-frontend: one
HTTP service, plain HTTP on the addresses the administrator chose (`[Bff] Bind` and `Port`), serving the web UI
built from `fe/` and the API it calls. Today every API route
beside the sign-in is for a signed-in user: the framework version, this host's name with the engine and
runtime versions its packages installed, the node's compute devices ([below](#the-node)), the manager's
instances with their state, the run verbs, the start-at-boot flag, an instance's tags, an instance's label
([below](#the-label-of-an-instance)), an instance's server file read and saved, the model profile
list and one model profile, read and saved, with its tags (a model profile is on when an instance profile's entry
lists it: the switch route went with the association routes, IP4f 3a378163), the server profile pool:
its list, a new profile, one profile read and saved,
and its delete
([below](#the-server-profile-pool)), the instance profile pool: its list, a new profile, one profile
read, its server profile switched, one model entry of it read, saved and removed, and its delete
([below](#the-instance-profile-pool)), and an instance's own pair: the instance profile it runs
switched and the address it listens on written, the instance page's two new sections (IP6f, de3f9d3f),
and an instance created and its record removed
([below](#creating-and-removing-an-instance)), and the node's model files and a Hugging Face repo's
GGUF files listed ([below](#the-hugging-face-file-listing)), the node's Hugging Face account read,
disconnected and connected by device code ([below](#the-hugging-face-account)), the node's logs read,
downloaded and followed and its live and past usage ([below](#the-logs-and-the-nodes-metrics)), the gateway's live traffic and
speeds ([below](#the-gateways-live-traffic-and-speeds)), and a model profile's model source
checked at a save; the manager checks its sign-in: the password and the
group `pai` (`PLAN.md` step 10).
Only the web UI's page at `/`, its files under `/assets/` and the three session routes answer without
a session: any other API route is 401 `session-required`, asking the manager nothing (user,
2026-11-19: a visitor who has not signed in sees only the sign-in page). The web UI is for
administrators only, members of the group `pai` (user, 2026-11-15): a right password of a `pai`
member signs in, a right password of anyone else is 403 `session-not-administrator`
(`fe/briefs/api-contract.md`). Behind
sign-in it has the Overview (version, instances), the About page (the framework's version and the operating system),
the node's page (`#/node`, the host's name, OS and kernel, each installed engine's version and backends, and each GPU's drivers, [below](#the-node)), an instance page (the server file, Start, Stop, Restart, start at boot, the instance's label set: all served)
and the Model profiles page (the model profile list plain, each row ending with a delete, and one model
profile's page read, saved and deleted: all served, [below](#the-model-profile-routes), no on/off switch on
either since IP5, 0d855368); on that page every settings card is editable, the Engine field, the
Assets card and the file picks read-only ([below](#the-web-ui-fe)).

**It runs as a service on Linux and Windows, never on macOS.** `xtask build` compiles it into
`build/<os>/cargo-target/release/`; the packaging is in
[docs/build-packaging.md](../../docs/build-packaging.md).

- Linux: the package `private-ai-framework-bff` (which requires `private-ai-framework-core`, not the
  engine) puts it in `/usr/libexec/private-ai/pai-bff` with `private-ai-bff.service`, enabled and
  started at install, stopped before an upgrade and started again after, stopped on removal. It runs as the static system user
  `private-ai-bff` (no home, no shell; created by the package's own sysusers.d entry), hardened with
  the sandbox `DynamicUser=` would imply written out: a `DynamicUser=` cannot work, because dbus-daemon
  drops a dynamic user's connection at `Hello` (on Ubuntu 26.04, dbus-daemon 1.16.2, `/api/instances`
  answered 503, that read being open to a request with no session then; sources in the unit's test in
  `xtask/src/linux/system_files.rs`). Checked on the real
  install of 2.99.1 on Ubuntu 26.04 (2026-11-14, by the user, a build from before the session gate of
  2026-11-19, which answered a request with no session): the service active, `/api/version`
  answered, `/api/instances` `[]` with 200, and 503 `unavailable` with the manager stopped.
- Windows: the framework's MSI installs the service `private-ai-bff` (`pai-bff.exe service`, automatic start,
  `NT SERVICE\private-ai-bff`, restarted after a failure). Its log is
  `%ProgramData%\private-ai\web\private-ai-bff.log` (`paths::web_log`, `pai_core::service_log`, OW6b),
  with a line with the time at each start and each clean stop, and between them what it prints on
  standard error, a bad `bff.ini` or a bind failure included. No user reads the folder; the web UI
  shows the file as the web service's log.
  In CI (run 43651545466, a `windows-2025` runner) it ran as that service, its path and account as
  declared, `/api/version` answering the framework version and `/api/instances` 200 (since run
  43654217880 listing exactly `default`, engine `llama.cpp`, state `inactive`, those builds answering a
  session-free request); nothing else has
  run on Windows, and the open checks are in the test plan of
  [installer/AGENTS.md](../../installer/AGENTS.md).

**It stops gracefully on SIGTERM (how systemd stops it) and Ctrl-C**: it stops accepting, ends the
open log streams (their bodies complete: at once for a client that reads), lets the other open
requests finish and exits 0, at most 20 s after the signal whatever a client does.
Under the Windows service manager the stop control does the same.

## Running it

**The address is `[Bff] Bind` and `Port` in `bff.ini`, in the system config directory**
(`paths::system_config_dir`: `/etc/private-ai/bff.ini` on Linux and macOS,
`%ProgramData%\private-ai\config\bff.ini` on Windows, `<root>/system-config/bff.ini` under
`PRIVATE_AI_DATA_ROOT`). `Bind` is the bind choice (BL4, b28d4040): `all`, or `localhost` and
interface names separated by commas (the grammar and how it resolves: "Bind choices and the dynamic
port" in [crates/README.md](../README.md#through-the-manager-linux-windows)). A file with no `Bind`
reads its earlier `Listen`, an `ip:port` (a host name such as `localhost:8590` is refused, nothing is
resolved), which the manager's start converts to `Bind` and `Port`. A missing file or key means
`127.0.0.1:8590` (the code default); a first install writes `Bind = localhost` and `Port = 23601`
(BL8b: [the ports](../README.md#default-tcp-ports)).

```ini
[Bff]
Bind = localhost
Port = 23601
```

- The service opens one socket per address the choice resolves to (`localhost` is `127.0.0.1` and
  `::1`, `all` one dual-stack `[::]`) and, when the choice names an interface, re-reads the interfaces
  every 10 s, opening a new address and closing a gone one; a choice that resolves to nothing listens
  on nothing and logs it, never on the wildcard (`serve.rs`). A `Bind` with `Port = 0` refuses the start.
- **The manager reads this same value** (`pai_core::bff_cfg`, the one place the file is parsed, shared
  with `crates/bff/src/listen.rs`): it holds this address against a server profile an instance runs, so
  saving such a profile on this port is refused naming `private-ai-bff`. No `bff.ini` is the default
  above; a file that cannot be read, or a `Listen` the service will not start on, answers no address
  and refuses nothing.
- Any address is accepted, a LAN address and the wildcard (`0.0.0.0`, `[::]`) included, served plain
  HTTP. The administrator's choice (user, 2026-11-17, a requirement change): told that the sign-in
  password then crosses the LAN in clear, they chose it over TLS in the bff and over an SSH tunnel.
  The web UI says so on the sign-in page and dialog when the connection is not encrypted (fe,
  b6710c7).

**A manager `Service` failure is logged** (LO2, `manager_errors.rs`): the bff writes the manager's message to its stderr as one line, the verb then the message quoted (`<verb>: "<message>"`), so a message cannot forge a second line; the client gets 502 `client-service-failed` and no detail. Under systemd that stderr is the `private-ai-bff` unit's journal (`journalctl -u private-ai-bff`; systemd's own behaviour for a service's stderr, not run here). The service's stderr on Windows is not checked.

**The name a request is addressed at is checked on every request**, the reads and the sign-in
included (`origin.rs` `guard`), and a `Host` line that is absent is answered (HTTP/1.0 sends none).
It names this bff when it is one of the machine's names (1aac8e1, c919ccd): its host name
(`gethostname(2)`; on Windows `GetComputerNameExW`), `<name>.local`, and
`<name>.<domain>` for each `search`/`domain` line of `/etc/resolv.conf` (on Windows the machine's DNS domain and the
DNS suffix of each connection that is up, which is where DHCP puts it); `[Bff] Hosts`,
comma-separated, replaces those when it names at least one name. The names are read at the bff's
start and, when `[Bff] Hosts` sets none, again on demand (42e5c23): a `Host` that is in none of the
names and is not `localhost` and not an address makes the guard read the host name and the
resolver's search domains once (`lib.rs` `try_router_at`'s source, no lock held across the read),
replace its list with the answer and answer the name when the fresh list carries it, so a search
domain that arrives with DHCP after the start is served without a restart; a name that stays
unknown is refused, and the machine is asked once per request. `localhost`, an IP literal and a
name already in the list ask it nothing. A `[Bff] Hosts` list is the whole list: the machine is
never read again. A call of `listen::load_hosts` reads it, and a `bff.ini` that cannot be read is
no refusal there: the machine's names stand, and `load` is the call that reports the file.
Beside the names: any IP literal (an IPv4 address, an IPv6
one in brackets, a zone id is no address), `localhost` and the loopback addresses (`127.0.0.0/8`,
`[::1]`) only when the listen serves the loopback, one of its addresses a loopback address or the
wildcard, never when it listens on LAN addresses only. Matches are exact, in any letter case, one trailing dot ignored
(the root of the DNS tree), so `aorus.bombicci.local.evil.example` and `aorus.bombicci.local..` are
out: that is the DNS-rebinding guard. Anything else is 403 `request-bad-host`, and the session cookie
is bound to the host that set it, never to a port, so a rebinding carries no session. A method that
is not a read is refused in addition, 403 `request-cross-origin`, when its `Sec-Fetch-Site` is
neither `same-origin` nor `none`, or its `Origin` is not the `Host`'s host and port.

**Every reply carries `X-Frame-Options: DENY` and `X-Content-Type-Options: nosniff`** (1aac8e1), the
guard's 403, the body cap's 413 and the router's own 404 and 405 included: the layer is outside the
guard and writes with `insert`, so each header stands once.

**The Content-Security-Policy** (LO1; `SECURITY_HEADERS` in `crates/bff/src/lib.rs`) is the same on every reply: `default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src data:; connect-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types 'none'`. `default-src 'none'` allows nothing not named below; `script-src`, `style-src` and `font-src 'self'` allow only the bff's own files, since the web UI has no inline script or style (`fe/ux/stub.py` sends the same string, its comment says so); `img-src data:` allows inline images; `connect-src 'self'` allows its calls to this bff; `form-action`, `base-uri` and `frame-ancestors 'none'` stop form posts, `<base>` rewriting and framing; `require-trusted-types-for 'script'` with `trusted-types 'none'` makes a string written into a script sink fail. The policy has no `upgrade-insecure-requests`, and the bff serves plain HTTP, so the browser does not rewrite the page's requests to https.

An unknown path under `/api/` answers 404 `{"key": "unknown-route", "args": []}` for any method, with no sign-in needed and the `Host` guard as the other routes (`origin::unknown_route`). Any other unknown path is a bare 404, and `/index.html` answers as `/` does.

| Exit code | When |
| --- | --- |
| 0 | `pai-bff --version`, which prints `pai-bff <version>`; a stop by SIGTERM, Ctrl-C or the service manager |
| 2 | Any other argument, or anything after `service` (usage error) |
| 1 | A refused `Listen`, `Bind` or `Port` value (a `Bind` with `Port = 0` included), an unreadable `bff.ini`, a bind failure or a serving error; `pai-bff service` outside the Windows service manager |

Every failure prints one `Error: ...` line on stderr naming the value, the file or the address. The
texts are the `bff-*` keys of `crates/core/strings/cli.toml`, found by the installed program in
`/usr/share/private-ai/strings/` on Linux (`paths::installed_share_candidates`). `pai-bff service`
hands the process to the Windows service dispatcher, which runs the same server. It serves on a current-thread tokio
runtime (axum).

| Route | Answer |
| --- | --- |
| `GET /api/version` | `{"version": "<framework version>", "name": "<host name>", "os": {"name": <text|null>, "version": <text|null>, "kernel": <text|null>}}` (e52480d: `name` as `GET /api/node` answers it, `os` read by the bff itself with `pai_core::host::os`, the machine the bff runs on), for a signed-in user; 401 `session-required` with no session, the manager not asked. The read asks the manager nothing and leaves the session's idle deadline where it was |
| `GET /api/instances` | `[{"id": "<id>", "label": "<text>|null", "engine": "llama.cpp"|"strata", "serverProfile": "<profile>|null", "state": "<state>", "port": <n>, "tags": [<text>, ...], "instanceTags": [<text>, ...], "boot": <bool>, "removable": <bool>, "instanceProfile": "<profile>|null", "hostname": "<host>|null", "bind": "<choice>", "dynamicPort": <bool>, "urls": ["<url>", ...], "converged": <bool>, "reason": {"key", "args"}|null, "pendingRestart": <bool>, "group": "<word>|null", "startOnRequest": <bool>|null, "switching": {"phase", "target", "stopping"}|null}]` from `private-ai-manager`, for a signed-in user, the llama.cpp rows first and then the Strata rows, each `engine` the row's own value (llama.cpp's when the manager answers no row for the id); 401 `session-required` with no session, the manager not connected to. The session gates the read and is not its principal: the list, the states, the server profiles, the ports, the tags, the labels and the start-at-boot flag are what the manager answers of the bff's own account, and the idle deadline stays where it was, the page polling this read ([below](#the-instances-from-the-manager)) |
| `POST /api/instances` | `{"engine", "instanceProfile"}` in, both strings, and an optional `label` (text): 201 `{"id", "port"}` with the id the manager drew and the port it picked from the range, once the manager wrote the instance, for a signed-in user, as that user, under the write's 15 s. An optional `id` must be a string when present and is never checked or sent: no id of the body reaches the manager. A body that is not those strings, and a body that still names `serverProfile`, are 400 `instance-malformed`, the manager not connected to; every rule of the instance itself is the manager's and keeps its key ([below](#creating-and-removing-an-instance)) |
| `DELETE /api/instances/{id}` | 204 with no body once the manager took the instance away, for a signed-in user, as that user, under the write's 15 s: 409 `instance-running` `[display name]` for one that is up and `instance-rekeying` `[display name]` for one the manager is moving (M8), 404 `client-no-instance` for an id the record does not name ([below](#creating-and-removing-an-instance)) |
| `PUT /api/instances/{id}/profile` | `{"instanceProfile": "<name>"}` in: 200 with the affected answer `{"running", "notConverged"}`, for a signed-in user, as that user, under the write's 15 s: 400 `profile-malformed` for a body that is not that one string, 404 `client-no-instance` for an id the record does not name, 422 `no-instance-profile-named` for a pool with no such section, 409 `stale-revision`, 409 `address-in-use`, 409 `bff-port-in-use` and 409 `gateway-port-in-use` ([below](#the-instances-profile-and-address)) |
| `PUT /api/instances/{id}/address` | `{"hostname", "port"}` in, the port a string and a `null` host the empty host, or the bind choice `{"bind", "port", "dynamicPort"}` (BL5): 200 with the affected answer, `bind` and `port` added for the bind choice, for a signed-in user, as that user, under the write's 15 s: 400 `address-malformed`, 404 `client-no-instance`, 422 `invalid-port` and 422 `invalid-hostname`, 409 `stale-revision`, 409 `address-in-use`, 409 `bff-port-in-use` and 409 `gateway-port-in-use` ([below](#the-instances-profile-and-address)) |
| `GET /api/engines` | `[{"id", "name", "version", "backends": [{"name", "version"}]}]` for a signed-in user, 401 `session-required` with no session: the engines the node installed, llama.cpp first, each `id` its package name (`llama.cpp`, `strata`) and `name` its display name; a Strata row is listed only with at least one backend package (98.B1). Read from the version files at each request, the manager not asked. |
| `GET /api/node` | `{"name": "<host name>", "api": "/api", "version": "<framework version>", "engines": [{"engine": "<engine>", "version": <text|null>, "backends": [{"name": "<suffix>", "version": <text|null>}]}], "os": {...}|null, "vulkan": "ok"|"none"|"failed"|null, "gpus": [{"pci", "vendor", "name", "driver", "version", "vulkan": {...}|null}]|null}`, for a signed-in user, `os`, `vulkan` and `gpus` from the manager's `NodeInfoAs` as that user (e52480d); no GPU memory since M7 (1528e692), a card's live and past VRAM being `GET /api/node/metrics` and its history ([below](#the-nodes-metrics)); 401 `session-required` with no session, the manager not asked. It leaves the session's idle deadline where it was ([below](#the-node)) |
| `GET /api/node/devices` | `{"probedAt": "<UTC text>|null", "ramMib": <int>, "cpuThreads": <int>, "devices": [{"id", "name", "backend", "totalMib", "freeMib"}]}`: the node's compute devices beside the host's RAM and logical CPUs, asked of the manager as the signed-in user, on a bound long enough for the engine probe it runs (35 s); 401 `session-required` with no session, the manager not asked ([below](#the-node)) |
| `GET /api/node/interfaces` | `[{"name", "up", "loopback", "addresses": [{"ip", "scope"}]}]`: the machine's interfaces as the manager's `NodeInterfaces` lists them, for a signed-in user, asked as the bff's own account on a read's bound (BL5); 401 `session-required` with no session, 503 `client-unavailable`, 502 `client-other` ([below](#the-node)) |
| `GET /api/logs/{log}` | `{"lines": [{"time": "<UTC text>"\|null, "text"}], "cursor", "truncated"}`: the newest 500 lines of a log, `{log}` one of `instance/<id>`, `gateway`, `manager`, `web`, for a signed-in user, read through the observer ([below](#the-logs-and-the-nodes-metrics)) |
| `GET /api/logs/{log}/download` | The same log's newest 10 000 lines, at most 5 MiB of text, as a `text/plain` attachment that is never cached ([below](#the-logs-and-the-nodes-metrics)) |
| `GET /api/logs/{log}/stream` | The log followed as server-sent events: `lines` batched over 250 ms, `gap`, `restarted` (Windows) and a heartbeat comment; 4 streams a session and 12 a bff ([below](#the-logs-and-the-nodes-metrics)) |
| `GET /api/node/metrics` | `{"readAt", "gpus", "ram", "ramReason", "cpu", "cpuReason", "cpuTempC", "cpuTempReason", "ramTempC", "ramTempReason"}`: the observer's newest sample, polled, bound 2 s; 503 `metrics-unavailable` when it does not answer, as on Windows until its service is installed ([below](#the-logs-and-the-nodes-metrics)) |
| `GET /api/node/metrics/history?range=<r>` | `{"range", "step", "series": [{"name", "points"}]}`, `range` one of `5m`, `1h`, `4h`, `24h`, `7d`, `30d`, bound 10 s; 503 `metrics-unavailable` as above ([below](#the-logs-and-the-nodes-metrics)) |
| `POST /api/downloads` | `{"repo", "file", "sidecars", "name"}` in: 202 `{"job"}` once the manager started a Hugging Face download, for a signed-in user, under the write's 15 s ([below](#downloads)) |
| `GET /api/strata/scan?profile=<id>` | The manager's scan of a llama.cpp model profile's GGUF files as `{"builds", "problems", "catalog"}` (`catalog`: the titles of the builds Strata can prepare, in its order, `[]` when its scan names none; core's `ScanAnswer`, its multi-word fields in camelCase: `canStart`, `optionalMissing`), for a signed-in user, as that user; 401 `session-required` with no session (before the query is read); 400 `model-profiles-malformed` for a missing or malformed `profile`; 422 `no-model-profile-named` and the keyed refusals with their key (S8d5, [below](#strata-prepare)) |
| `POST /api/strata/prepare` | `{"profile", "build", "mtp", "vision", "instanceProfile"?}` in: 202 `{"job"}` once the manager started the Strata prepare as a download job, for a signed-in user, under the write's 15 s; 400 `downloads-malformed` for a body of another shape ([below](#strata-prepare)) |
| `GET /api/downloads` | `{"jobs": [{"job", "state", "name", "repo", "done", "total", "profile", "error", "engine", "phase", "shadow", "source", "shadowName"}]}` in start order, for a signed-in user; a poll that moves no idle deadline; `{"jobs": []}` on Windows ([below](#downloads)) |
| `DELETE /api/downloads/{job}` | 204 with no body: without a query the job is cancelled and its partial kept, with `?discard=1` its partials are dropped; any other query is 400 `downloads-malformed` ([below](#downloads)) |
| `GET /api/settings` | The node's settings as the manager reads them (`pai_core::client::node_settings_json` of its `NodeSettings`: `settings`, an object keyed by setting id, each `{value, effective, reason, default}`, on Windows the `node.models-dir` row also `"windows": true` (the page's Windows texts, brief 125; absent elsewhere), and, on `web.listen` and `gateway.listen`, `bind`, `port`, `legacy`, `revision` and `urls` (BL5s, [below](#the-node)), the `gateway` row of another shape (present while the gateway is installed, GQ2c): each of `inFlight`, `queueLength`, `queueWait`, `bodySize`, `affinityTtl` (GW5c), `keepalive` (GQ7b, booleans where the figures are numbers), `keepaliveIdle`, `keepaliveInterval` and `keepaliveCount` a `{value, effective}` (`value` null when the file holds no line or no boolean, `effective` the figure or switch in use), and each switching figure `switchStay`, `switchIdle`, `switchCooling`, `switchClose`, `switchStop`, `switchStart`, `switchWait`, `switchHeld` and `switchRetryAfter` a `{value, effective}` too (`value` null without a line), beside `revision` (the section's) and a keyed `reason`, null when every line passes (the `default` of the four rows, the text of the value the node uses when its file says nothing, is added by the bff from the `pai-core` constants, 144a1f00; the `gateway` row has none), and the gateway unit `{installed, enabled, state, open}`, `open` the manager's `no`, `loopback` or `network`: whether the gateway answers without a key and to whom, NK2 a0f0fe91, [crates/README.md](../README.md#through-the-manager-linux-windows)), asked as the bff itself on a read's bound (`node.rs` `settings`, NS3); a page read; 401 `session-required` with no session, the manager not asked; 503 `client-unavailable` when there is no manager or it is late, 502 `client-other` otherwise, no detail (`tests/node_settings.rs`) |
| `PUT /api/settings/{setting}` | `{"value", "expected"}` in, `expected` a string, the file's line the page read (`""` for none) or for a listen setting the row's `revision`, `value` a string (an empty one removing the line) or for a listen setting the bind choice `{"bind", "port"}` (BL5): 204 with no body once the manager wrote it, for a signed-in user, as that user, under the write's 15 s, except a `web.listen` write that moves the address: 200 `{"url"}` (NS4b, 144a1f00, NS5c 08c6bf8e; `web.listen`, `gateway.listen` and `node.engine-ports`, [below](#the-node)) |
| `PUT /api/settings/gateway` | `{"value": {"bind", "port", "inFlight", "queueLength", "queueWait", "bodySize", "affinityTtl", "keepalive", "keepaliveIdle", "keepaliveInterval", "keepaliveCount"}, "expected"}` in, every member optional and `null` removing one (`keepalive` a JSON boolean; GW5c, GQ7b), a member outside the list `gateway-setting-invalid`, the value forwarded to the manager as JSON text member for member, the manager judging it alone (GQ3, `ARCHITECTURE.md` "Waiting for a place"): 204 with no body once the manager wrote gateway.ini, for a signed-in user, as that user, under the write's 15 s; 422 `{key, args, field}` with `field` the member the refusal names, the figures' keys `inFlight`, `queueLength`, `queueWait`, `bodySize`, `affinityTtl`, `keepalive`, `keepaliveIdle`, `keepaliveInterval` and `keepaliveCount`, the `bind-*` keys `bind`, `node-listen-invalid` and `node-port-in-engine-range` `port`; 422 `{key, args}` without `field` for `gateway-setting-invalid` and `gateway-not-installed`; 409 `node-setting-changed` for a stale revision; the other answers as `PUT /api/settings/{setting}` (`node.rs` `settings_write`, `gateway_setting_refusal`, `tests/gq3_gateway_setting.rs`) |
| `PUT /api/instances/{id}/start-on-request` | `{"enabled": <bool>}` in: 200 `{"enabled"}`, read back from the instance's row, for a signed-in user, as that user, under the write's 15 s: 400 `instance-malformed`, 404 `client-no-instance`, 409 `instance-rekeying`, the rest as `PUT .../boot` (GW10a, `control.rs`, `tests/gw10a_turns.rs`) |
| `PUT /api/instances/{id}/turns` | `{"with": ["<id>", ...]}` in, the whole set the instance takes turns with: 204, for a signed-in user, as that user, under the write's 15 s: 400 `instance-malformed` (another body, `{id}` itself or a repeat), 404 `client-no-instance`, 409 `instance-rekeying` and 409 `exclusive-group-boot` `[name, group]` (GW10a) |
| `GET /api/gateway/routes` | The gateway's routing synopsis joined with the manager's instances: 200 `{"paths": [{"path", "endpoints", "models": [{"name", "available", "instances": [{"id", "engine", "label", "port", "state", "health", "listed", "routed", "startable", "switching", "endpoints", "service", "config"}]}], "answeredByGateway"}]}`, for a signed-in user, a peeked read (a poll leaves the idle deadline); 401 `session-required`; 503 `gateway-unreachable`; 502 `client-other`; 422 `gateway-not-installed` on Windows ([below](#the-gateway-routing-synopsis); GS111b1 f75b74a9, `gateway_routes.rs`, `tests/gs111b1_gateway_routes.rs`) |
| `GET /api/gateway/traffic` | The gateway's live traffic as server-sent `traffic` events, for a signed-in user, a peeked read ([below](#the-gateways-live-traffic-and-speeds)) |
| `GET /api/gateway/speeds?range=<r>` | Each configuration's prefill and generation speed: `5m` live and `1h` to `1y` from the observer, for a signed-in user; `poll=1` leaves the idle deadline ([below](#the-gateways-live-traffic-and-speeds)) |
| `GET /api/gateway/speeds/configurations` | The configurations that have a history, for a signed-in user ([below](#the-gateways-live-traffic-and-speeds)) |
| `GET /api/gateway/enabled` | The gateway unit alone, read through the manager's node settings, the same read `GET /api/settings` answers its `gateway` object from; the read has no `As` form, the manager checks no signed-in user for it (only the gateway's own account is refused), the bff's session check the only gate; on a read's bound, the session's idle deadline not moved (a poll): 200 `{"installed", "enabled", "state", "open"}`, the manager's fields unchanged, `installed: false` where there is no gateway; 401 `session-required`; 403 `session-not-administrator` ending the session, defensive here; 503 `client-unavailable`, 502 `client-other` (GL1, NK2 a0f0fe91; `node.rs` `gateway_enabled_read`, `tests/gateway_enabled_read.rs`; Settings > Gateway polls it every 5 s) |
| `PUT /api/gateway/enabled` | `{"enabled": <bool>}` in: the gateway's unit switched on (started now and at every boot) or off through the manager's `SetGatewayEnabledAs`, for a signed-in user, as that user, under the write's 15 s; 200 `{"installed", "enabled", "state", "open"}` read back after the switch, a start that failed answering 200 with `state` `failed`; 401 `session-required` checked first; 400 `settings-malformed` for any other body, the manager not asked; 422 `gateway-not-installed`, the session kept; 403 `session-not-administrator` ending the session; 502 `client-service-failed` when the service manager refused; the write's 503 and 504 otherwise (NS7b f9b5404c, `node.rs` `gateway_enabled_write`, `tests/gateway_enabled_write.rs`; the Settings > Gateway Switch, NS7c 9982f41f) |
| `GET /api/gateway/keys` | The gateway's API keys through the manager's `ListApiKeysAs`, as the signed-in user, on a read's bound: 200 `{"keys": [{"id", "name", "created", "createdBy"}]}` in the record's order, `created` in unix seconds, under `Cache-Control: no-store`, a row never carrying the key's text nor its hash; 401 `session-required` checked first; 502 `api-key-record-invalid` when the record is broken; 403 `session-not-administrator` ending the session; the read's 503 otherwise (GK1 c79281ad, `node.rs` `gateway_keys_list`, `tests/gateway_keys.rs`; the keys card of Settings > Gateway lists them, GK2a ea57f78a) |
| `POST /api/gateway/keys` | `{"name": <text>}` in, through `CreateApiKeyAs`, as that user, under the write's 15 s: 201 `{"id", "key"}` under `Cache-Control: no-store`, the one place the key's text exists after the manager's answer, the write **never retried** (a retry would make a second key), a 504 `client-timeout` the lost answer, so the page lists again; 401 `session-required` checked first; 400 `gateway-key-malformed` for a body that is not that object with one string, the manager not asked; 422 `api-key-name-invalid` with `field` `name`; 409 `api-keys-full` (`args` the limit, 64); 502 `api-key-record-invalid`; 503 `api-key-no-random`; 403 `session-not-administrator` ending the session; the write's 503 and 504 otherwise (GK1 c79281ad, `node.rs` `gateway_key_create`; the card's create shows the text once, GK2b) |
| `DELETE /api/gateway/keys/{id}` | The key removed through `DeleteApiKeyAs`, as that user, under the write's 15 s: 204 with no body, the gateway refusing the key's requests within 5 s, at its next config pull; the last key deleted, it asks no key at all from that pull on (NK5 51d8d5cd), and the keys card's confirmation of that delete says so, naming the network when the saved address reaches beyond the machine (NK4 babc4c9a, `fe/src/GatewayKeys.tsx`); 401 `session-required` checked first; 404 `api-key-unknown` for an `{id}` that is not 8 lowercase hex, the manager not asked, and for a key the manager does not know; 502 `api-key-record-invalid`; 403 `session-not-administrator` ending the session; the write's 503 and 504 otherwise (GK1 c79281ad, `node.rs` `gateway_key_delete`) |
| `POST /api/session` | Signs in, for anyone: `{"user"}` and the session cookie ([below](#the-session)) |
| `GET /api/session` | `{"user"}` of the cookie's session, for anyone |
| `DELETE /api/session` | Signs out, for anyone: 204, the cookie cleared |
| `GET /api/instances/{id}/server` | The instance's `server@<server_profile>.ini`, the server profile its record names, with its defaults and limits, for a signed-in user ([below](#the-server-file-of-an-instance)) A Strata id answers 404 `client-no-instance`: its profile is not llama.cpp's file ([below](#the-server-file-of-an-instance)) |
| `PUT /api/instances/{id}/server` | The form's save of that file, for a signed-in user; a Strata id answers 404 `client-no-instance` and writes nothing ([below](#saving-the-server-file)) |
| `POST /api/instances/{id}/start`, `/stop`, `/restart` | The run verb as the signed-in user: 204 once the manager accepted the job, no body, the state is not in the reply (the page polls `/api/instances`); 401 with no session, 403 ending the session when the manager refused that user, 404 for no such instance, 503 `client-unavailable` with no manager, 504 `client-timeout` for a verb handed over the manager and then not answered within the write's 15 s or lost with the manager (the job may have been taken; the session lives on), 502 `client-service-failed` when the service manager refused the job, 502 `client-other` for anything else, and 409 `{"key", "args"}`, no `field`, for a refusal of the state the job is asked over: a start or a restart of an instance with no model profile is `instance-no-model-profiles` `[id]` and the session lives on (`crates/bff/src/control.rs`) |
| `GET /api/instances/{id}/boot` | `{"enabled"}`, for a signed-in user; 401 `session-required` with no session, the manager not connected to. The read reads the session as a gate and never moves its idle deadline, so the page can poll it, and connects as the bff's own account: the manager's refusal of that connect is of the bff's account, so it ends no session. The failures are `/api/instances`' |
| `PUT /api/instances/{id}/boot` | `{"enabled": <bool>}` in, `{"enabled"}` out, read back from the manager on the same connect, for a signed-in user: 400 `boot-malformed` for a body that is not that JSON, the other answers as the verbs |
| `PUT /api/instances/{id}/tags` | `{"tags": [<text>, ...]}` in, 204 with no body once the manager wrote the instance's own list, for a signed-in user: 400 `tags-malformed` for a body that is not that list, 422 `server-bad-tags` (`field: "tags"`) for a list the manager's rule refuses ([below](#the-tags-of-an-instance)) |
| `PUT /api/instances/{id}/label` | `{"label": <text>}` in, 204 with no body once the manager wrote the instance's name beside its id, the empty text clearing it, for a signed-in user: 400 `instance-malformed` for a body that is not that object, 422 `instance-bad-label` and `comment-markers` (`field: "label"`) for a text the manager's rule refuses, 409 `instance-label-taken` `[label, other-id]`, no `field`, when another instance holds the label ([below](#the-label-of-an-instance)) |
| `GET /api/profiles/names` | `{"server": {<id>: <name>}, "instance": {...}, "model": {...}}` for a signed-in user, all three keys even when a pool is empty; its failures are those of the pools' reads ([below](#profile-names)) |
| `PUT /api/profiles/server/{id}/name`, `PUT /api/profiles/instance/{id}/name` | `{"name"}` in, 204 with no body; 400 `server-profile-malformed` or `instance-profile-malformed` for a body that is not that one key; a taken or bad name is 409 or 422 ([below](#profile-names)) |
| `PUT /api/profiles/model/{id}/name` | `{"name"}` in, 200 `{"running", "notConverged"}`; 400 `model-profiles-malformed` for a body that is not that one key; a taken or bad name is 409 or 422 ([below](#profile-names)) |
| `GET /api/profiles/model` | The model profile rows for a signed-in user, llama-server's global `[*]` never among them: `[{"id", "name", "model", "usedBy", "tags", "engines"}]`, `engines` one `{"id", "available"}` per form ([below](#the-list)); a `model-tags.ini` that cannot be read fails the list as the other records do (MT2, 65bae318) |
| `POST /api/profiles/model` | `{"id", "from"}` or `{"id", "values"}` in: a new model profile, 201 `{"id"}`, for a signed-in user, under the write's 15 s; `name` in place of `id` is a create by name, 201 `{"id"}` the manager drew ([below](#the-create-and-the-delete)) An optional `engine` (a create by `name` only): `strata` writes the profile to Strata's pool, `{"name", "from"?}` or `{"name"}` with no source and no `values` (98.B2); an engine the node does not list is 422 `unknown-engine` with `field` `engine`, before the manager is asked. |
| `DELETE /api/profiles/model/{id}` | 204 with no body once the manager removed a model profile no instance profile lists, for a signed-in user, under the write's 15 s; a listed one is 409 `model-profile-assigned` `[id, "<a>, <b>"]` ([below](#the-create-and-the-delete)) |
| `DELETE /api/profiles/model/{id}?files=<roles>` | `files` a list of `model`, `mmproj`, `draft`, `ple`, each once: 200 `{"running", "notConverged", "removed", "kept", "failed", "outside", "strataKept"}` the profile removed with the files of the asked roles, for a signed-in user; a file another profile still links is 409 `model-profile-file-shared` `[path, profile...]` (one value per other profile, never joined) and nothing is removed ([below](#the-delete-with-its-files)) |
| `GET /api/profiles/model/{id}/files` | `{"files": [{"role", "path", "shards", "size", "usedBy", "deletable"}]}`: the files the model profile links that exist, in the order `model`, `mmproj`, `draft`, `ple`, for a signed-in user; 404 `no-model-profile-named` for an unknown id ([below](#the-delete-with-its-files)) |
| `PUT /api/profiles/model/{id}/tags` | `{"tags": [<text>, ...]}` in: 204 with no body once the manager wrote the profile's list in `model-tags.ini` (MT2, 65bae318; no revision, the file is not `models.ini`), for a signed-in user, under the write's limit as the delete's. 400 `tags-malformed` for a body that is not that object of strings, 422 with `field` `tags` for a list the manager refused, 404 `no-model-profile-named` for a profile the manager does not hold, 401 `session-required` with no session |
| `GET /api/profiles/model/{id}/document` | One model profile across the engines, for a signed-in user: `{"id", "name", "values", "tags", "revision", "usedBy", "shadows", "forms"}` ([below](#the-model-profile-page)) |
| `PUT /api/profiles/model/{id}/document` | The model profile page's save of the keys that changed: `{"revision", "values"?, "forms"?}` in, `{"revision", "running", "notConverged"}` out, for a signed-in user ([below](#the-save)) |
| `DELETE /api/profiles/model/{id}/forms/{engine}` | NB7: `RemoveModelProfileFormAs`, 200 `{"running", "notConverged"}`; 409 `model-profile-assigned`, 404 `no-model-profile-named` for a profile with no form there, an engine that is not `llama.cpp` or `strata` 404 `unknown-route` with the manager not asked |
| `GET /api/profiles/server` | The node's server profiles, the manager's rows in its order, for a signed-in user: `[{"id", "name", "engine", "port", "tags", "instance", "usedBy"}]` (a Strata row, `engine` `strata`, also carries `engineAvailable`, false when Strata is not installed), `instance` the id of the instance running the profile, `null` when none does, `usedBy` the instance profiles naming it ([below](#the-server-profile-pool)) |
| `POST /api/profiles/server` | `{"engine", "id", "port"}` in: a new profile of the defaults, 201 `{"id"}`, for a signed-in user. `{"engine", "name"}` in place of `id` (and `from`) is a create by name: the manager draws the id and answers 201 `{"id"}`; an `id` beside `name`, or a non-null `port`, is 400 `server-profile-malformed` ([below](#profile-names)). `from` beside `port` copies `server@<from>.ini` byte for byte; a source that is not there is 422 `no-server-profile-named` with `field: "from"` ([below](#the-server-profile-pool)) |
| `GET /api/profiles/server/{id}` | The profile's own `server@<id>.ini` as the instance route's document, gaining `name`, `instance`, `usedBy` and a `defaults.StateDir` of the instance that runs it, for a signed-in user ([below](#the-server-profile-pool)) A Strata profile (the manager lists it as `strata`) answers `{"engine": "strata", "engineAvailable", "values", "defaults", "backends", "revision", "usedBy", "instance"}` from `strata/server@<id>.ini`; its save writes that file, a key outside the eight Strata keys is 422 `server-unknown-key` with `field` the key (98b.B1). |
| `PUT /api/profiles/server/{id}` | The form's save of that file, `{"revision", "values"}` in, `{"revision", "running"}` out with the state of the instance using the profile, for a signed-in user ([below](#the-server-profile-pool)) A Strata profile saves to `strata/server@<id>.ini` through the same route (98b.B1). |
| `DELETE /api/profiles/server/{id}` | 204 with no body once the manager removed a profile no instance names, for a signed-in user ([below](#the-server-profile-pool)) |
| `GET /api/profiles/instance` | `{"rows": [{"id", "name", "server", "models": [<model id>, ...], "shadowCount": <n>, "usedBy": [<instance id>, ...]}]}`: the pool's rows in the pool's own order, each original model once in the file's order (a Shadow counts as its `same-as`, STEP 31; each profile's text is read per row, as the bff's own read of the pool), `shadowCount` the number of entries (Shadows) of the profile, each counted once (brief 89.1), as the signed-in user. `usedBy` is computed by the bff from the instance rows' `instanceProfile`, no verb answering it ([below](#the-instance-profile-pool)) Each row carries `engine`, the engine of its server profile (`llama.cpp` or `strata`), from the manager's server profile list (98.B3); absent when the transport cannot list them. A row of a Strata server profile also carries `engineAvailable`, false when Strata is not installed. |
| `POST /api/profiles/instance` | `{"id", "server"}` in, two strings: 201 `{"id"}`, as the signed-in user, under the write's 15 s. `{"name", "server"}` or `{"name", "from"}` in place of `id` is a create by name: 201 `{"id"}` the manager drew ([below](#profile-names)). `{"id", "from"}` copies the profile `<from>`, its `[<from>]` section and every `[<from>/<model>]` entry: 201 `{"id"}`. Either `from` form takes an optional `carry`, a non-empty array of model profile ids kept in the body's order: the copy carries only those entries, rendered in the source's order; absent, it carries every entry as today (S20b, f63aacae). A body that is not those two strings is 400 `instance-profile-malformed`, the manager not connected to, as is a `carry` that is not a non-empty array of strings or a `carry` with no `from`; `server` with `from` is 422 `instance-profile-bad-source`; a source the pool does not hold is 422 `no-instance-profile-named` with `field: "from"`; a carry id the source lists nowhere is 422 `no-instance-profile-model` with `field: "carry"`. Every rule of the name and of the server profile is the manager's ([below](#the-instance-profile-pool)) |
| `GET /api/profiles/instance/{id}` | `{"id", "name", "server", "models": [{"id": <model id>, "keys": <n>, "values": {<key>: <value>…}, "enabled": <bool>}], "usedBy", "revision"}`: the profile's page, `models` one row per entry, its `id` the entry's id (a Shadow's, STEP 31; a Shadow's row adds `name` and `shadowOf: {id, name}`), with the count of its keys (`keys` counts every key, the name key too) and its `values`, the entry route's map with the same filter (`instance_pool::entry_values`, 86.1), `revision` the SHA-256 hex of the profile's own sections, both read out of the pool text `GetInstanceProfile` answers; a pool with no such section is 404 `no-instance-profile-named`, answered from that text before the record is asked ([below](#the-instance-profile-pool)) |
| `DELETE /api/profiles/instance/{id}` | 204 with no body once the manager took the profile away, as the signed-in user: 409 `instance-profile-in-use` naming an instance that runs it, 404 `no-instance-profile-named` ([below](#the-instance-profile-pool)) |
| `PUT /api/profiles/instance/{id}/server` | `{"server"}` in: 200 with the affected answer `{"running", "notConverged"}`. No revision: the switch is one set-like change, the manager refusing it on its own. The instances the new server profile does not fit are rows of `notConverged`, not a refusal; a name that is not on the node is 422 `no-server-profile-named` with `field: "server"` ([below](#the-instance-profile-pool)) |
| `POST /api/profiles/instance/{id}/models` | `{"model"}` in, an optional `name` (the Shadow's name, STEP 31) and the optional source pair `fromProfile`/`fromModel`, both or neither: 201 `{"id", "name", "running", "notConverged"}`, `id` the Shadow the manager drew and `name` the name it took, a Shadow of the model profile holding no keys, or, with the source, the hardware keys of the source entry `[<fromProfile>/<fromModel>]` (S17c, dd6f498f). Without `name` the Shadow takes the model profile's served name (characters outside the model id charset become `-`), or the first free of `<name>_cp01`, `<name>_cp02`... when that is taken; a `name` that is not text is 400 `instance-profile-malformed`, a blank one is the manager's 422 `invalid-model-profile-id` marking `name`, a name another Shadow of the profile holds is 409 `profile-name-taken` marking `name`. The add is a create, not a replace: the entry's keys belong to its save. One source field present or a source that is not text is 400 `instance-profile-malformed`, the manager not asked; a source the pool has not, its profile or its entry, is 422 with `field: "from"`, a missing target the plain add's 404. 422 `no-model-profile-named` with `field: "model"` for a model profile that is not there; a source given as a model the profile holds several Shadows of is 409 `instance-profile-model-several`, its args the Shadow ids; a source named with no profile is never sent (`instance-profile-source-missing`, 400). A model may be added any number of times: the retired 409 `instance-profile-model-listed` is no answer any more ([below](#the-instance-profile-pool)) The answer carries `enabled`: `true` for llama.cpp; for a Strata profile, the new configuration as the manager left it, `false` when another is already on (98d.B1). |
| `GET /api/profiles/instance/{id}/models/{model}` | `{"profile", "server", "model", "values", "enabled", "revision"}`: the entry's page, `enabled` its switch (35a, 2794c33e: `false` for a switched-off Shadow, `true` otherwise), its keys as the file holds them, the name keys left out, and the same hash the profile's page answers, both out of one text; `{model}` names the entry: its Shadow's id or name (several are 409 `instance-profile-model-several` naming the Shadow ids); a Shadow adds `name` (its display name) and `shadowOf: {id, name}` (the original's id and served name); an entry the profile lists nowhere is 404 `no-instance-profile-model` ([below](#the-instance-profile-pool)) A Strata entry carries `engine: "strata"` and `engineAvailable` (98d.B1). |
| `PUT /api/profiles/instance/{id}/models/{model}` | `{"values", "revision"}` in: 200 with `{"revision", "running", "notConverged"}`, the NEW hash beside the affected answer, so the page saves again without reading again. `values` holds a string to write or `null` the key the entry is not to hold (the model profile save's rule), and another value is 422 `model-profiles-malformed`; `values` may also hold `display-name`, which renames the Shadow (STEP 34, a `null` or an absent one keeps the name; the other name keys stay 422 `model-profile-stay-key`) and `same-as`, the ID of another model profile with a form on the profile's engine (step 44: that line moves, the id, place, on/off state, name and keys kept; a `null` or an absent one keeps the model; an unknown id or one with no form on this engine is 422 `no-model-profile-named`, field `model`; on Strata a key the new model does not take is refused with the start's key: `strata-shape-key`, `strata-kv-value`, `strata-model-key-missing`, `strata-expert-profile-save-twice`; nothing written on a refusal; a running instance serves the new model after its restart): the manager checks the name as a Shadow's name is at creation (the model id charset, an empty value included: 422 `invalid-model-profile-id`) and unique, ignoring case, among the profile's OTHER entries (every other entry's id, `same-as` and `display-name`; the entry may take another letter case of its own name), 409 `profile-name-taken`, each answered `{"key", "args", "field": "name"}` by `names::name_refusal` before `write_failure`, nothing written; the entry is written whole, so the page sends every value with the name, and an instance that runs the profile serves the new name only after its restart (it is in `running`, the restart offer; the gateway's `/v1/models` follows the render within its 5 s pull); a client addressing the entry by its OLD name gets 404 after the rename, so address it by its Shadow id; a body nothing can be made of is 400 `model-profiles-malformed` and a body with no revision 422 `model-profiles-malformed`, neither asking the manager; `{model}` resolves as the GET does (a Shadow's id or name), and the model of two Shadows is 409 `instance-profile-model-several` naming both, before the revision is compared; a hash that is not the pool's own is 409 `stale-revision`, no write asked ([below](#the-instance-profile-pool)) |
| `DELETE /api/profiles/instance/{id}/models/{model}` | 200 with the affected answer, the entry taken away; an entry the profile lists nowhere is 404 `no-instance-profile-model` ([below](#the-instance-profile-pool)) |
| `PUT /api/profiles/instance/{id}/models/{model}/enabled` | `{"enabled"}` in, a boolean: 200 with the affected answer `{"running", "notConverged"}`. `{model}` resolves as the entry routes do (an entry id or a Shadow's name; an original entry answers 404 `no-instance-profile-model`, and several Shadows named alike are 409 `instance-profile-model-several`), the Shadow switched on or off in the pool as the signed-in user; a body that is not JSON or whose `enabled` is not a boolean is 400 `instance-profile-malformed`, the manager not asked; an unknown profile or entry is 404 `no-instance-profile-named` or `no-instance-profile-model` (35c) For a Strata profile, switching a second configuration on is 409 `strata-one-model` with `args: []` and no `field` (98d.B1). A Strata profile's refusal is 409 `strata-one-model` with `args: []` and no `field` (98d.B1). |
| `GET /` | The embedded `index.html`, for anyone |
| `GET /assets/{*path}` | The embedded file at `assets/<path>`, for anyone |

Other methods on these routes are 405, any other path 404. Only a path in the embedded table
matches, so `..` reaches nothing else. Content types go by extension: HTML, JavaScript
(`text/javascript`), CSS, anything else `application/octet-stream`.

Checked by hand on Linux from the debug build (2026-11-14): `--version` exits 0, an unknown argument
2, `0.0.0.0:8590` and `localhost:8590` exit 1; on `127.0.0.1` it answered `/api/version`, `/` as
`text/html`, 405 to a `POST` and 404 elsewhere. Under `PRIVATE_AI_DATA_ROOT` `/api/instances`
answered 503 `{"error":"unavailable"}` (the error shape before `{"key", "args"}`) and a `POST` to it
405. That bff predates 1aac8e1, and the session gate of 2026-11-19: `/api/version` and
`/api/instances` answered a request with no session in that build, and answer 401
`session-required` now. `0.0.0.0:8590` is an address it serves now (pinned by
`parse_accepts_an_address_off_loopback`, `tests/listen.rs`), and nothing here was repeated against a
LAN address.

Checked by hand on Linux from the debug build with the web UI embedded (2026-11-15, bff at ecdf076,
fe at 9c2c326, under `PRIVATE_AI_DATA_ROOT`): `/` served the built `index.html`, its two
`/assets/` files 200 as `text/javascript; charset=utf-8` and `text/css; charset=utf-8`, byte for
byte `fe/dist`; `GET /api/session` 401 `session-required`; a JSON `POST /api/session` 503
`session-unavailable`, a non-JSON body (or no `application/json`) 400 `session-malformed`, an empty
password 401 `session-bad-credentials`, none with a `Set-Cookie`; `/api/instances` 503
`client-unavailable`. In headless Firefox the Overview showed the version and "The manager is not
running or does not answer.", a sign-in attempt the session-unavailable message with the password
cleared and focused, and `#/instances/default` the sign-in form with "Sign in to see this page.".
That bff predates de07ddf: the manager checks sign-in now, so the 503 of a `POST` and the sign-in
form of an instance page are what a page shows only where there is no manager to ask (a test
redirect, or a machine with the manager down). It also predates the session gate of 2026-11-19: that
`/api/instances` 503, and the Overview showing the version with no sign-in, are what a request with no
session got then; the read answers 401 `session-required` now and the Overview is behind sign-in.

## The instances from the manager

An instance's id is 8 lowercase hex digits the manager draws (`pai_core::ids::generate_id`). The display name is
the record's `Label`, else `<engine> :<port>` (`ids::instance_display`), and a refusal's `args` carry that name. The
rows below carry no `display` field (the UL2 contract named one; the list does not answer it): the id is in
every row for the links, and the `label` is the only name a row carries.

`GET /api/instances` asks `private-ai-manager` for `ListInstances` and `Instances`, then `Status` of
each instance, and `GET /api/profiles/server` asks `ServerProfiles` ([below](#the-server-profile-pool)):
the four calls the manager answers without authorization. What the bff calls beyond them is
`Authenticate`, what sign-in makes ([below](#the-session)), the `As` form of a guarded method naming
the session's user, what a signed-in route makes ([below](#the-server-file-of-an-instance)), the tags
write ([below](#the-tags-of-an-instance)), the label write ([below](#the-label-of-an-instance)), the
pool's create, delete, document and save
([below](#the-server-profile-pool)), the model profile list, create, delete and save with the reads of
the model profile pool and of the instance profile pool ([below](#the-model-profile-routes)), the
instance's create and
removal ([below](#creating-and-removing-an-instance)) with its instance profile and its address
([below](#the-instances-profile-and-address)), and the instance
profile pool's verbs on one connect as the user, the record `Instances` riding the same connect
for `usedBy` ([below](#the-instance-profile-pool))
(`crates/bff/src/lib.rs`). The server profile list and document ride the instance profile pool read for
their `usedBy`, on the same connect as the signed-in user (IP4g: [below](#the-server-profile-pool)).

| Status | Body | When |
| --- | --- | --- |
| 200 | `[{"id", "label", "engine", "serverProfile", "state", "port", "tags", "instanceTags", "boot", "removable", "instanceProfile", "hostname", "bind", "dynamicPort", "urls", "converged", "reason", "pendingRestart"}]` in the manager's order, `[]` when there is none | Every call answered; an instance removed between the calls is left out |
| 401 | `{"key": "session-required", "args": []}` | The request's cookie names no live session: `connect` is never called, no `Set-Cookie` goes out |
| 503 | `{"key": "client-unavailable", "args": []}` | No manager to reach (none running, macOS), or no full answer within 5 s |
| 502 | `{"key": "client-not-authorized", "args": []}` | The manager refused a call |
| 502 | `{"key": "client-other", "args": []}` | Any other failure |

- **The state is the manager's name** (`InstanceState::name()` in `pai-core`: `active`, `inactive`,
  `activating`, `deactivating`, `failed`, or an unknown name passed on as is). The engine is
  `llama.cpp`, the only engine today (`ENGINE_LLAMA_CPP` in `lib.rs`). The error body is only the
  strings key with empty args, never the manager's detail.
- **`serverProfile` is the server profile the instance runs**: the name the record of `instances.ini`
  carries, as the manager spells it, `null` when its section names none, from the same `Instances`
  call as the port and the tags.
- **`label` is the name the administrator gave that instance beside its id**: the `Label` of its
  section of `instances.ini`, with the spaces and tabs of its ends already off as the manager wrote it,
  from the same `Instances` call. `null` is no label: a section with no `Label`, and no row for the
  instance. The bus has no null, so there the manager answers the empty string for a section with no
  label and the client reads it as `null`; over the pipe a row of a manager that answers no `label`
  field is likewise no label, and the list stands (an older manager whose rows have the old shape is a
  failed read, not a list of no labels). The label is a name for the page, nothing the engine reads:
  the id stays what names the unit, the service and the files ([below](#the-label-of-an-instance)).
- **The port and the tags come from `Instances`**: `port` is the port the instance's server profile
  names, `0` when its section names no profile or the record cannot be read; `tags` is the server
  profile's `Tags` followed by the instance's own, in that order with the repeats removed
  (`tags_of_row` in `lib.rs`), `instanceTags` the record's own list. An instance with no row is
  listed with `0` and the two empty lists, and a `Instances` call that fails is no rows for any of
  them: the read still answers 200.
- **`boot` is that instance's start at boot**, read from the manager's `BootEnabled` for each id the
  list carries, over the same connect as the state. One that cannot be read is `null` on that item
  and fails nothing: the list is answered in full, and the page shows no start-at-boot row for that
  tile. `GET /api/instances/{id}/boot` stays: the instance page reads it, and reads it again after a
  write.
- **`removable` is `true` on every row**: the list answers the literal (`crates/bff/src/lib.rs`), since the manager
  protects no id any more (M8). The removal refuses a running instance anyway ([below](#creating-and-removing-an-instance)).
- **`instanceProfile` and `hostname` are the record's two names** (IP4d, 870fa961, the manager's rows
  carrying them since IP4b, 4db952c7, protocol `4`): the instance profile the instance's section of
  `instances.ini` binds, and the `Hostname` of that section, each `null` when the record carries
  neither, the instance taking its bind from its server profile then. The page reads them, and the two
  writes of [below](#the-instances-profile-and-address) are what change them.
- **`bind`, `dynamicPort` and `urls` are the instance's bind choice** (BL5 deceded8, BL5u b46560ac; the
  manager's rows: "Bind choices and the dynamic port" in
  [crates/README.md](../README.md#through-the-manager-linux-windows)): `bind` the section's choice in
  its canonical text (`all`, `localhost`, `eno1, wlan0`), `""` when it holds none; `dynamicPort` its
  `DynamicPort` flag; `urls` the urls its address gives on the row's port today (the choice's, or the
  url of a `Hostname` literal, a wildcard read as `all`), `[]` for no address. A row the manager does not
  answer has `""`, `false` and `[]`.
- **`converged`, `reason` and `pendingRestart` are the manager's states of the row**, read off
  `Instances` (IP4d, 870fa961): `converged` false goes with a `reason` of `{"key", "args"}`, the
  manager's key of the check the row fails and its args, `pendingRestart` is true only while its unit is Active
  and the instance is not what the render says (decision PR). An instance with no `Instances` row is `converged` true, no
  `reason` and `pendingRestart` false: the three are extra, like the port and the tags. The download
  warning DW5 added as `warning` is gone since CM8a (6bed1b97).
- **A new connection per request**, so a manager started after the bff is seen at the next request.
  The connect and the calls run on a blocking thread under one 5 s timeout (`MANAGER_TIMEOUT` in
  `lib.rs`) that covers the connect. The routes that write a file, the server save, the model profile
  create, delete and save, the pool's create, save and delete, the instance profile pool's writes, the
  instance's create, removal, profile and address writes, the run verbs, the start at
  boot write, the tags write and the label write, run under the longer
  `WRITE_TIMEOUT`
  ([below](#saving-the-server-file), [below](#the-instance-profile-pool)).
- **Under `PRIVATE_AI_DATA_ROOT` it dials nothing** and answers 503 `client-unavailable`, so a test never
  reaches the real manager.
- **Reaching it**: on Linux the system bus (`org.privateai.Manager1`), whose policy lets every user
  send to the manager; neither call asks polkit, and with no session the bff's user `private-ai-bff` gets no
  `control` (`auth_admin`). On Windows the pipe `\\.\pipe\private-ai-manager`, whose SDDL gives
  `NT SERVICE\private-ai-bff` the interactive client's rights; its token is neither interactive, nor an
  administrator's, nor a member of `pai`, so the manager refuses it `control` and `configure`
  ([installer/AGENTS.md](../../installer/AGENTS.md)): the bff has no right of its own on either OS.
  A guarded call of a signed-in route goes as the `As` form of the method naming that user, which the
  manager answers for this account alone and for a user it finds a member of `pai` at that call
  ("Through the manager" in [crates/README.md](../README.md#through-the-manager-linux-windows)).
  The two calls of `/api/instances` passed the pipe in CI (run 43651545466); its `Instances` call,
  `Authenticate`, sign-in's call, and an `As` call have not crossed it, and the refusals are
  type-checked only.

### The tags of an instance

`PUT /api/instances/{id}/tags` takes `{"tags": [<text>, ...]}` and asks the manager's
`SetInstanceTags` as the signed-in user, under the write's 15 s (`WRITE_TIMEOUT`, `control.rs`). The
session is checked first, so no request reaches the manager without one.

| Status | Body | When |
| --- | --- | --- |
| 204 | no body | The manager wrote the list. Nothing is read back: the browser refreshes when it wants the tags |
| 400 | `{"key": "tags-malformed", "args": []}` | The body is not `application/json`, is not read, its `tags` is not a list, or an item is not a string; the manager is not connected to |
| 401 | `{"key": "session-required", "args": []}` | No session; the manager is not connected to, so a body of the wrong shape is 401 and not 400 |
| 403 | `{"key": "session-not-administrator", "args": []}` | The manager refused the write as this user (a member of `pai` at sign-in, removed since): the session ends, as on every guarded write |
| 404 | `{"key": "client-no-instance", "args": []}` | No such instance, or the manager refuses the id (`NoInstance`, `InvalidId`) |
| 413 | `{"key": "payload-too-large", "args": []}` | A body over 64 KiB, by the extractor, after the session check and before the manager is connected to |
| 422 | `{"key", "args", "field": "tags"}` | The manager's rule refused the list: `checks::tags_rule`, answering `server-bad-tags` with its reasons, the same rule and the same words as the server profile's tags ([below](#saving-the-server-file)). The session stays signed in: a refusal of a value is no refusal of the user |
| 503 | `{"key": "client-unavailable", "args": []}` | No manager to reach, or the 15 s ran out before the list was handed over |
| 504 | `{"key": "client-timeout", "args": []}` | The list was handed over and its outcome is unknown: the 15 s ran out after it, or the manager was lost after it. The session lives on |
| 502 | `{"key": "client-service-failed", "args": []}` | The system's write of the record failed (the manager's `Service`) |
| 502 | `{"key": "client-other", "args": []}` | Any other failure, never with the manager's detail |

- **The manager writes `Tags` into the instance's own section of `instances.ini`**, one action record
  for the whole call, and applies the rule before it reads the record: a list it refuses leaves every
  file untouched (`set_instance_tags` in
  [crates/manager/src/manager/service.rs](../manager/src/manager/service.rs)).
- **The route is pinned by `tests/instances.rs`**, over the fake manager: the write of a list answers
  204, an empty list clears the tags, no session is 401, no such instance 404, a list the manager's
  check refuses is 422 with the check's key and values, a body it cannot read is 400 with the manager
  never connected to, no manager 503. The 413 of a body over the cap is the extractor's, by the code.
  The 503 and 504 of a slow or lost manager are `tests/write_timeouts.rs`, as on the other single-call
  writes ([below](#saving-the-server-file)).

### The label of an instance

`PUT /api/instances/{id}/label` takes `{"label": <text>}` and asks the manager's `SetInstanceLabel` as
the signed-in user, under the write's 15 s (`WRITE_TIMEOUT`, `control.rs`). The session is checked
first, so no request reaches the manager without one. The label is the name the page shows beside the
id, nothing the engine reads: the id stays what names the unit `llama.cpp@<id>` and the instance's own
files, and nothing renames it (slice IL1 and IL2; the design:
[ARCHITECTURE.md](../../ARCHITECTURE.md) "Instance labels").

| Status | Body | When |
| --- | --- | --- |
| 204 | no body | The manager wrote the text. Nothing is read back: the browser refreshes when it wants the label |
| 400 | `{"key": "instance-malformed", "args": []}` | The body is not `application/json`, is not read, has no `label`, its `label` is not a string, or is not an object; the manager is not connected to. A body carrying an extra key beside `label` is read as the label alone |
| 401 | `{"key": "session-required", "args": []}` | No session; the manager is not connected to, so a body of the wrong shape is 401 and not 400 |
| 403 | `{"key": "session-not-administrator", "args": []}` | The manager refused the write as this user (a member of `pai` at sign-in, removed since): the session ends, as on every guarded write |
| 404 | `{"key": "client-no-instance", "args": []}` | No such instance, or the manager refuses the id (`NoInstance`, `InvalidId`) |
| 413 | `{"key": "payload-too-large", "args": []}` | A body over 64 KiB, by the extractor, after the session check and before the manager is connected to |
| 422 | `{"key", "args", "field": "label"}` | The manager's rule refused the text (`checks::instance_label`): `instance-bad-label` for a text over 64 characters or holding a control character, `comment-markers` for one holding `;` or `#`, each with the text as its one arg. The session stays signed in: a refusal of a value is no refusal of the user |
| 409 | `{"key": "instance-label-taken", "args": [label, other-id]}` | The label is another instance's, the rule ignoring letter case. No `field`: the clash is between two rows and the page has no control to mark. The session lives on |
| 503 | `{"key": "client-unavailable", "args": []}` | No manager to reach, or the 15 s ran out before the text was handed over |
| 504 | `{"key": "client-timeout", "args": []}` | The text was handed over and its outcome is unknown: the 15 s ran out after it, or the manager was lost after it. The session lives on |
| 502 | `{"key": "client-service-failed", "args": []}` | The system's write of the record failed (the manager's `Service`) |
| 502 | `{"key": "client-other", "args": []}` | Any other failure, never with the manager's detail |

- **The bff trims the text, the manager judges it**: the trim of the spaces and tabs of the ends is the
  same one `checks::instance_label` applies, so a space the page leaves at the edges changes nothing on
  the way, and the `args` of a 422 carry the trimmed text, the one the file would have held. A text of
  nothing but spaces is the empty text.
- **The manager writes `Label` into the instance's own section of `instances.ini`**, and the empty text
  removes the key, leaving no label (`set_instance_label` in
  [crates/manager/src/manager/service.rs](../manager/src/manager/service.rs)). It applies the rule
  before it reads the record, so a refusal leaves every file untouched; the label is unique among the
  node's other instances ignoring letter case, judged under its write lock, and an instance changing
  the letter case of its own label relabels itself, it does not clash with the text it carries. The
  label rides nothing the engine reads, so the write works while the instance runs and nothing
  restarts.
- **The page's fallback is the engine and the port**: `GET /api/instances` carries the row's `label`
  ([above](#the-instances-from-the-manager)) and the page shows it where there is one and
  `llama.cpp :9931` where there is none, the id as the secondary name. A pencil after the instance
  page's heading, named for editing the display name, opens a Display name field whose Save is this
  route: its hint names the fallback an empty text goes back to and says the ID, the service, the
  files and the address stay; an unchanged text sends nothing, an empty one clears the label, and the
  focus goes back to the pencil. 17f's **Rename** button is gone (17f2, 4c53fb5). A 504 leaves the
  page saying the write is not confirmed (f70d631, `fe/briefs/api-contract.md`
  `PUT /api/instances/{id}/label`).
- **The route is pinned by `tests/instance_label.rs`**, over the fake manager: 15 tests
  (`cargo test -p pai-bff --test instance_label`: 15 passed, rerun 2026-11-23 on the tree at 5ec6cf8,
  where the whole `pai-bff` was 718/718, the tester's rerun with binary freshness pinned), pinning that
  the trimmed text reaches the manager and answers 204, an empty text clears the label, no session is
  401 (a body of the wrong shape among them), no such instance 404, a text the manager's check refuses
  is 422 with its key, its text and `field` "label", a label another instance holds is 409 with the
  label and that id and no `field`, a body it cannot read is 400 with the manager never connected to, no
  manager 503, and the manager refusing the writer ends the session. The 413 of a body over the cap is
  the extractor's, answered after the session check (`a_body_over_the_cap_is_413_after_the_session_check`),
  and `the_label_route_answers_only_the_write` pins that `GET`, `POST` and `DELETE` on it are the
  router's 405, read before the session and asking the manager nothing. The 503 and 504 of a slow or
  lost manager are `tests/write_timeouts.rs`, as on the other single-call writes
  ([below](#saving-the-server-file)), and `tests/instances.rs` pins the `label` key of the list.

## The node

`GET /api/node` (`crates/bff/src/node.rs`) answers what this host is and what its packages installed.
Like `GET /api/version` it is gated by a session and leaves the session's idle deadline where it was:
401 `session-required` with no live session. Unlike it, it asks the manager for the host's facts
(e52480d, slice AN4): `NodeInfoAs` as the signed-in user, in a blocking task, within
`NODE_INFO_TIMEOUT` (10 s, `lib.rs`; the manager's Vulkan child has 8 s of its own). A manager that is
not there or answers past the bound is still 200, `os`, `vulkan` and `gpus` `null` and
`"nodeInfo": {"key": "client-unavailable", "args": []}`; any other client failure the same with
`client-other`; the manager refusing the user is 403 `session-not-administrator`, and the session
ends. With no failure `nodeInfo` is absent. The web UI reads it for the node's page
([below](#the-web-ui-fe)).

| Field | From |
| --- | --- |
| `name` | `listen::hostname`, the same host name the `Host` guard reads: `gethostname(2)` on Unix, `GetComputerNameExW(ComputerNameDnsHostname)` on Windows (type-checked only); `localhost` when the machine names itself nothing |
| `api` | `/api`, a constant: the fe builds a route out of it |
| `version` | The framework's version, the same one `GET /api/version` answers |
| `engines` | `pai_core::versions::installed` of each engine's versions folder (llama.cpp's, then Strata's: `node::shipped_versions_dirs`), merged to one row per engine, the first folder naming an engine winning and llama.cpp listed first; read at every request, so an engine upgrade shows without a restart of the service |
| `os` | `{"name", "version", "kernel"}` of the manager's `NodeInfo` (os-release's `NAME` and `VERSION_ID`, the kernel release), each a string or `null` |
| `vulkan` | The manager's Vulkan word: `ok`, `none` (no loader or no GPU driver) or `failed` (the child timed out, crashed or printed what does not parse) |
| `gpus` | One `{"pci", "vendor", "name", "driver", "version", "vulkan": {"driver", "info"}\|null}` per GPU in the manager's order (at most 32), sent as the manager answered them, with no memory (M7, 1528e692: the observer's [metrics](#the-nodes-metrics) carry it): the bff renames, caps and judges nothing ([crates/README.md](../README.md#through-the-manager-linux-windows), `NodeInfo`) |

- **The versions are the packages' own files**, one per package at `versions/<package>`
  ([docs/build-packaging.md](../../docs/build-packaging.md)): the engine's `llama.cpp` and one per
  runtime `llama.cpp-<suffix>`, the suffix lower-case letters and digits (`cuda`, `rocm`, `vulkan`).
  Only a regular file of at most 128 bytes counts, a symlink is not a file here; its version is the
  file's first line trimmed and printable ASCII, an empty file is a `null` version, and an engine is
  listed only when its own file is there: its `backends` are the other files, sorted by name.
- **Each engine has its own folder** (`pai_core::bff_cfg::versions_dir_of`, `crates/core/src/bff_cfg.rs`;
  `node::shipped_versions_dirs` lists llama.cpp's, then Strata's, and `merged_installed` reads them to one
  row per engine, the first folder naming an engine winning, llama.cpp first): on Linux
  `/usr/share/private-ai/<package>/versions` (`llama.cpp`, `strata`), under the test redirect
  `<PRIVATE_AI_DATA_ROOT>/versions/<package>`; on Windows llama.cpp's is `<engine install dir>\share\versions`,
  the engine's install folder from `HKLM\Software\llama.cpp` `InstallDir` (`versions_dir`), and Strata has
  none. A folder the install does not ship (macOS, a tree build) is no engine, and a folder that cannot be
  read answers the same as an empty one: `engines` is `[]` when none reads.
- **The compute devices are `GET /api/node/devices`** (`node.rs` `devices`, 66b2bb3, the design's G2 in
  [ARCHITECTURE.md](../../ARCHITECTURE.md)): unlike the document, this read asks the manager, as the
  signed-in user through `DevicesAs`, in a blocking task over one connect and one call, and
  `Sessions::current` moves the session's idle deadline (it is a page read, not a poll). The answer is
  the manager's probe of `llama-server --list-devices` in the probe's own order, the CPU pseudo-device
  already left out by the manager, each row the id `device` takes, the product name, the backend (the
  id with the digits the engine appends taken off: `ROCm0` is `ROCm`), and the device memory in MiB
  **as it was at the probe**: `probedAt` is that moment as UTC text (`2026-11-20T09:14:03Z`), `null`
  when no probe answered. No list is 200 with `devices: []`, never an error page: a node with no card
  has nothing to distribute. Beside the list travels the host's own inventory (a1a3458): `ramMib`,
  the node's total RAM in whole MiB, and `cpuThreads`, the logical CPUs its process may use, read by
  the manager off the machine it runs on (`crates/core/src/host.rs`, put into the document by
  `devices_document`: `/proc/meminfo`'s `MemTotal`, `GlobalMemoryStatusEx`, `available_parallelism`)
  and answered whatever the probe did, the two being the host's and not the engine's. Each 0 is the
  host's own "no figure" (a reading that failed) and travels as it is: the bff scales, rounds and
  interprets nothing. The bound is `DEVICES_TIMEOUT` (35 s, `lib.rs`): the manager's own probe bound
  `GPU_PROBE_TIMEOUT` (30 s) plus the transport's 5 s, because the first read of a node starts a
  llama-server on it to read its cards. Its failures are the model profile reads'
  (`model_profiles::read_answer`): 403 `session-not-administrator` and the session ended when the
  manager refused that user, 503 `client-unavailable` for no manager or an answer that does not land
  within the bound, 502 `client-other` for anything else, never the manager's detail. Three pages of the web
  UI read it through `fe/src/GpuSplit.tsx`: `NodePage.tsx`, `ServerProfilePage.tsx` and
  `InstanceProfileModelEntry.tsx`.
- **The node's model files are `GET /api/node/model-files`** (`node.rs` `model_files`, da525bd, slice
  M3 of "Choosing the model file on the web" in [ARCHITECTURE.md](../../ARCHITECTURE.md)): the same
  shape as the device list, the manager's `ModelFilesAs` as the signed-in user (its gate is the
  device list's, `control` asked quietly), in a blocking task over one connect, on the read's 5 s
  `MANAGER_TIMEOUT`, its failures the model profile reads' (`model_profiles::read_answer`). The
  document is the manager's reply sent as it arrived: `source` is `"local"`, `dir` the models folder
  as an absolute path (`manager.ini`'s `[Node] ModelsDir`, else `paths::default_models_dir`:
  `/var/lib/private-ai/models` on Linux, `%ProgramData%\private-ai\models` on Windows), `files` one `{"path", "size", "shards", "category"}`
  per `.gguf` under it (`path` the full path as the walk spells it, the text a model profile's
  `model` key carries, `size` the bytes of that row's file, `shards` its shard count (1 for a single
  file), `category` the first subfolder under `dir` or `null`), and `truncated`. The walk is the
  manager's: 6 folders deep, at most 5 000 rows kept and 50 000 entries visited
  (`MODELS_WALK_MAX_DEPTH`, `MODELS_WALK_MAX_FILES`, `MODELS_WALK_MAX_ENTRIES`,
  [crates/manager/src/manager/service.rs](../manager/src/manager/service.rs) `walk_models_dir`: a
  folder whose name starts with `.`, a symlink or other non-file, and a shard that is not the first
  of its set, are passed by, so a split model is one row, its first shard's). A folder missing, not
  a folder or unreadable is a 200 with `files: []` and `error` the keyed `models-dir-unreadable`
  naming it: the picker shows an empty list with a text, the call does not fail. **The New model profile form reads it**
  (`fe/src/ModelSource.tsx`).
- **The machine's interfaces are `GET /api/node/interfaces`** (`node.rs` `interfaces`, BL5 deceded8):
  the manager's `NodeInterfaces` asked as the bff's own account (`connect(None)`; the list moves no
  right) in a blocking task on the read's 5 s, to a signed-in user, the session's idle deadline moved.
  The document is the list as the manager answers it: one `{"name", "up", "loopback", "addresses"}` per
  interface, each address `{"ip", "scope"}`, `scope` one of `loopback`, `link-local`, `private` and
  `public` (the classes: [crates/README.md](../README.md#through-the-manager-linux-windows),
  "`NodeInterfaces()`"). 401 `session-required` with no session, the manager not asked; 503
  `client-unavailable` for no manager or a late answer, 502 `client-other` otherwise. The gateway's address
  section of Settings > Network reads it once at arrival (66a, 0c7b198e: `fe/src/SettingsNetwork.tsx`,
  `fe/src/BindChoice.tsx`); the web service's own address has no choice yet (66b).
- **The listen rows carry the bind choice** (BL5s cf784b27): `web.listen` and `gateway.listen` of
  `GET /api/settings` add `bind` (the file's `Bind` in canonical text, `null` without one), `port` (its
  `Port`, else the port of its `Listen`), `legacy` (the `Listen` literal while the file holds no
  `Bind`, else `null`), `revision` (the SHA-256 of the section's `Bind`, `Port` and `Listen` lines, the
  `expected` of a save; `null` when the file holds none of them) and `urls` (the choice's urls on the
  port, `[]` without a `Bind`); the other two rows do not carry them.
- **A node setting is written by `PUT /api/settings/{setting}`** (`node.rs` `settings_write`, NS4b,
  144a1f00): the manager's `SetNodeSettingAs` as the signed-in user, which judges the value alone
  ([crates/README.md](../README.md#through-the-manager-linux-windows), "The node settings"); the
  manager writes `web.listen`, `gateway.listen`, `node.engine-ports` and `node.models-dir`
  (NS6a 831773c4; on Windows with its own checks, NS6w-2, and the read marks the row `windows`).
  It also writes `web.session-idle` (`bff.ini` `[Bff] SessionIdle`, minutes, 15 to 1440, an empty
  value for the default; 204, no restart; 422 `session-idle-invalid` `[given, 15, 1440]`; the
  read's row is absent with an older manager).
  A listen setting's `value` may be the bind choice `{"bind": "<choice>", "port": <n>}` (BL5, a
  string `bind` and a number `port`, another shape 400 `settings-malformed`), handed to the manager
  as the JSON text, with the row's `revision` as `expected`; the manager writes `Bind` and `Port` and
  removes `Listen`, and a literal value goes back to `Listen`. Its refusals are 422 `{key, args,
  field}`, `field` the setting's name, among them `bind-invalid`, `bind-loopback-interface`,
  `bind-interface-unknown` `[name]` and `bind-no-address`. A `web.listen` choice answers 200 `{"url"}`
  on every write (`moved_bind_url`: `all` the request's `Host` name, `localhost` `127.0.0.1`, an
  interface choice the request's `Host` when it is a literal among the choice's addresses, else its
  first address over the interface list read from the manager after the write, and the loopback
  literal when that read fails or the choice resolves to nothing); a `gateway.listen` choice answers
  204.
  `web.listen` (NS5, 08c6bf8e): the manager writes `[Bff] Listen` in `bff.ini` (an empty value is
  the install's `127.0.0.1:23601`, also the default `GET /api/settings` reads for it) and restarts
  the bff after 2 s, so the answer reaches the browser first; the bff answers 200 `{"url"}` (`node.rs`
  `moved_url`: a specific IP as itself, the wildcard as the request's `Host` name, loopback as
  `127.0.0.1` or `[::1]`), or 204 when the value equals `expected` (an empty one read as 23601), which
  moves nothing. A `gateway.listen` write on an active gateway restarts it through the service
  manager (a refusal is 502 `client-service-failed`). The checks answer in this order: 401 `session-required` with no session, the manager not
  asked; 413 `payload-too-large` over `origin::MAX_BODY`; 400 `settings-malformed` for a body that is
  not those two strings, before 404 `node-setting-unknown` `[setting]` for a name outside those of
  `GET /api/settings`, neither asking the manager. The manager's refusals: 422 `{key, args, field}`
  for a refused value, its check's key and values, `field` the setting's name; 422 `{key, args}` with
  no `field` for an address another holder has, `bff-port-in-use` `[]`, `gateway-port-in-use` `[]` or
  `address-in-use` `[instance]`; 409 `node-setting-changed` when the file's line is no longer
  `expected`; 403 `session-not-administrator`, which ends the session; 502 `client-service-failed`
  when the service manager refused the gateway's restart, its message out of the body; on the time
  limit 503 `client-unavailable` while the write was never handed over the manager and 504
  `client-timeout` once it was, the outcome unknown. `tests/node_setting_write.rs` (8 tests) pins
  the 401, the 204 as the signed-in user, the 422 with `field`, the 409, the 404, the 403 and the
  400; the per-holder `AddressInUse` mapping, the 502, the 413 and the 503/504 split are the code's
  mapping, untested (`PLAN.md` NS4b). Settings > Network calls it, one section per setting (NS4c, brief 55; the web UI's address with a confirmation and a "moved" panel on the 200, NS5d 3865866f, brief 57).

## The gateway routing synopsis

`GET /api/gateway/routes` (GS111b1, f75b74a9, `gateway_routes.rs`; the design in `ARCHITECTURE.md` "The routing synopsis for the web UI") answers, for each path the gateway offers, the models on it and the instances that serve each. A read for any signed-in user, peeked: it leaves the session's idle deadline where it was, so a poll does not keep a session alive. The whole read is bounded by the read deadline. Two asks, in order:

1. The gateway's admin socket, `/run/private-ai-gateway/admin.sock` (a constant, `GATEWAY_SOCKET`, no `bff.ini` key), one frame `{"read":"routes"}` ([crates/README.md](../README.md#the-gateway-pai-gateway-linux), "Admin socket"). No socket, a late answer or a `not-ready` frame is 503 `gateway-unreachable`; any other error frame or a frame of another shape is 502 `client-other`.
2. The manager's `Instances`, as the bff's own account (no principal), failing as `GET /api/instances` does: 503 `client-unavailable`, 502 `client-not-authorized`, 502 `client-other`.

The answer is `{"paths": [{"path", "endpoints", "models": [{"name", "available", "instances": [{"id", "engine", "label", "port", "state", "health", "listed", "routed"}]}]}]}`. `available` is whether `/v1/models` lists the name. An instance also carries `endpoints` (the model's, `null` when the gateway does not say), `service`, `startable`, `switching` and, when the gateway says it, `config` (the id of the configuration the model is); each path's `answeredByGateway` lists the endpoints the gateway answers itself. Only a backend whose row the manager still lists is kept, so an instance removed since the gateway's last pull does not show; each model's instances are the llama.cpp rows first, then the others, each in the manager's row order. `state` is the synopsis's word turned into the instance list's (`active`, `inactive`, `activating`, `deactivating`, `failed`); `health` is `up`, `down` or `unknown`; `listed` and `routed` are the synopsis's flags for that model on that backend. Today the gateway offers one path (`/v1`), so `paths` has one member. 401 `session-required` is checked first, before either ask. On Windows the admin socket is the pipe `\\.\pipe\private-ai-gateway`, asked only when the gateway's service account owns it (GW8e). `tests/gs111b1_gateway_routes.rs` pins it; the live traffic window reads it (`fe/src/GatewayRoutes.tsx`).

## The gateway's live traffic and speeds

The traffic is read from the gateway's admin socket
([crates/README.md](../README.md#the-gateway-pai-gateway-linux)), the speeds and the list from the
observer ([crates/README.md](../README.md#the-observer-pai-manager-observer-linux)). None asks the
manager. On Windows the same routes read the same services over their named pipes (GW8e, OW5).

- **`GET /api/gateway/traffic`** is a stream of `event: traffic`, `data: {"traffic": [...],
  "engines": [...]}`, rebuilt field by field, the newest only for a slow reader. A `traffic` row is
  `engine`, `id`, `path`, `model` and counts of requests by phase (`queued`, `receiving`, `held`,
  `reading`, `working`, `answering`, `sent`, `answered`). An `engines` entry is `engine`, `id`,
  `model`, four rates (`readingRate`, `answeringRate`, `lastReadingRate`, `lastAnsweringRate`) and
  the token counts `promptRead`, `promptTotal` and `written`, `null` when unknown: read and total
  from Strata, read and written from llama.cpp, only while exactly one request reads, or writes, at
  that model. It never moves the idle deadline and ends with the session. At most 8 such streams a
  bff, and at most 4 a session together with the log streams: past either, 429
  `gateway-traffic-full`. Before the stream: 503 `gateway-unreachable`, 422
  `gateway-traffic-unsupported` (an older gateway), 502 `client-other`
  (`gateway_routes.rs`, `tests/lt3_gateway_traffic.rs`).
- **`GET /api/gateway/speeds?range=5m[&config=<id>][&instance=<id>][&poll=1]`** answers
  `{"range": "5m", "step": 5, "start", "configurations": [{"config", "name", "engine", "instances",
  "current", "use", "prefill", "generation", "untimed", "average", "marks"}], "unread"}`
  (`gateway_speeds.rs`, `tests/sh11e_speeds.rs`), made by the observer from the journals when asked.
  `prefill` and `generation` are 60 places of 5 s, each `{"t", "rate", "context"}` or `null` where
  there was no work: the speed of one request, tokens over seconds, summed over the
  configuration's instances (or the one `instance` names). Listed are the configurations with a
  point and those named by the newest run of an instance; with `instance`, only those with a point
  of it or with it in `current`. `current` holds the ids of the instances whose newest run reports
  its own answers and serves the configuration; `use` is `text`, `embedding`, `rerank` or `null`.
  At `5m`, `untimed` is 0, `average` and `context` are `null` and `marks` is empty. 400
  `metrics-bad-range` or `metrics-bad-series` for a bad query; 502 `client-other` when the observer
  could not read the journal; else it fails as the history does.
- **The history**, `range` `1h`, `4h`, `24h`, `7d`, `30d` or `1y`, needs `config` (without it, 400
  `metrics-bad-series`). The answer has the same shape, its `step` that of the range (5 s, 20 s,
  2 min, 15 min, 1 h, 1 day) and `configurations` empty when nothing is stored. A point's `context`
  is the average prompt length (processed and cached) behind it; `average` is `{"prefill",
  "generation"}` over the range, each `{"rate", "context"}` or `null`; `untimed` counts the answers
  with no usable timings. `marks` are the changes inside the range, newest first:
  `{"t", "instance", "kind", "version", "before", "after"}`, `kind` `version` (with the new engine
  version) or `settings` (`version` `null`). `before` and `after` are the answers of that instance
  from the previous change to this one and from this one to the next, also outside the range:
  `{"answers", "prefill", "generation"}`, a phase `{"rate", "context"}` or `null`, both `null`
  under 20 answers; a side is `null` when the store holds no sums for it (SH10a, cc4d1a6d;
  `tests/sh4_speeds.rs`). The history fails as the node's metrics history does
  ([below](#the-logs-and-the-nodes-metrics)).
- **`GET /api/gateway/speeds/configurations`** answers `{"configurations": [{"config", "name",
  "engine", "instances", "first", "last"}], "unread"}`: every configuration with a history, `name` and
  `engine` those of the newest answer, `first` and `last` in Unix seconds.
- **`unread`**, at the top of every range and of the list, holds the ids of the instances whose
  speeds are not being recorded from their journal and that the manager's record still names, `[]`
  when none (with `instance`, that id or nothing).

## The logs and the node's metrics

Five routes read the node's logs and its usage (LV4 to LV6c, M5; `crates/bff/src/logs.rs`,
`observer.rs`, `metrics.rs`; the design in [ARCHITECTURE.md](../../ARCHITECTURE.md) "LV: the log
screen, read by a small observer service" and "Always running, and the node's metrics"). All five
stand behind the session and the `Host` guard. On Linux they read through the observer,
`pai-manager observer` ([crates/README.md](../README.md#the-observer-pai-manager-observer-linux)),
over its socket `/run/private-ai-observer.sock` (`OBSERVER_SOCKET`, a constant, never a `bff.ini`
key): one request per connection, the manager pipe's framing, the signed-in user as the principal.
The node page and the metric windows read the two metrics routes (briefs 70 and 130, `fe/src/node.ts`):

- **The node page** shows live tiles (`fe/src/NodeTiles.tsx`): CPU and RAM under System, and each GPU's Use
  and Memory in its block under GPUs, each with the figure, its temperature and a chart of the last 5
  minutes; a tile with no source is left out. Every 5 s, while the tab is visible and Live updates is on (on
  at every arrival), it reads `/api/node/metrics` and `/api/node/metrics/history?range=5m&poll=1`: an open
  page renews no session by these reads.
- **A metric's window** (`fe/src/MetricScreen.tsx`; `#/metrics/cpu`, `/ram`, `/gpu/<pci>`,
  `/vram/<pci>`, the bare `#/metrics` going to `#/node`) opens from a tile, without banner or menu
  (`WindowLink.tsx`). It charts the metric and, where held, its temperature (two `series=` reads) over 1h
  (the default), 4h, 24h, 7d or 30d. While visible and Live updates is on it reads again one bucket of the
  range after the last answer (5, 20, 120, 900, 3600 s; after a failed read, 30 s at most) with `poll=1`,
  so it keeps no session alive; opening it and choosing a range renew the session. When the session has
  ended the charts stay, with a Sign in button. Opening a chart's figures turns Live updates off.

The log
screen (`fe/src/LogScreen.tsx`, `logStream.ts`; brief `fe/briefs/129-log-window.md`) calls the three
log routes. It has no menu entry: Show log on an instance's page and in Settings > Gateway, and the two
links of Settings > System (manager, web service), open each log in a window of its own, without banner
or menu (`WindowLink.tsx`; `#/logs/<log>`, the bare `#/logs` going to the Overview). Follow is on at
arrival and goes on while the window is hidden. A scroll up by the reader turns it off at once: the view stays
and the stream stays open, so Jump to newest counts the new lines and the session lives. The switch, Jump to
newest or scrolling back to the end turns it on again, from the end; turning it off by the switch closes the
stream. A lost stream is asked again from the last cursor,
waiting longer after each failure (30 s at most), and `log-bad-cursor` re-reads the tail; a
`log-unknown` turns Follow off. While lines or heartbeats arrive, the window reads the tail again every
5 minutes, which keeps the session alive (the stream route alone does not). When the session has ended,
the lines stay, with a Sign in button.
The observer is installed
and running on this node since 2026-12-12 (its unit's journal). Tests: `tests/lv4_logs.rs`,
`tests/lv5_stream.rs`, `tests/m5_metrics.rs`, `src/logs_tests.rs`, `src/logs_windows_tests.rs`.

### The logs

`{log}` is `instance/<id>`, `gateway`, `manager` or `web`. An instance id is checked first against the
manager's instance list read as the signed-in user (the read `GET /api/instances` makes); an id the
list does not hold, and any other name, is 404 `log-unknown` with the observer not asked.

- **The tail**, `GET /api/logs/{log}` (`current`): the newest 500 lines,
  `{"lines": [{"time", "text"}], "cursor", "truncated"}`, oldest first, `time` the UTC text of the
  entry's whole seconds or `null`, `cursor` where a stream may resume, `truncated` when the observer
  cut its answer (a cap, or its 5 s kill of a slow journal read).
- **The download**, `GET /api/logs/{log}/download` (`current`): the newest 10 000 lines and at most
  5 MiB of their text, one per line, `<UTC time> <text>` or the text alone, `text/plain;
  charset=utf-8`, an attachment named `<log>-<host>-<stamp>.log` (the log's `/` a `-`, the host kept
  to `[A-Za-z0-9._-]`), `Cache-Control: no-store`; a last line (`log-download-cut` in `cli.toml`)
  says so when a cap cut it.
- **The stream**, `GET /api/logs/{log}/stream` (`peeked`, so it never moves the idle deadline):
  `text/event-stream`, resumed from `Last-Event-ID`, which the bff judges first: at most 512 bytes of
  `[A-Za-z0-9=;_-]`, not leading with `-`, else 400 `log-bad-cursor`. With none it starts at the
  log's end. The source's first answer is read before the 200, so its refusal is the status. Lines
  are gathered for 250 ms into one `event: lines` (`id:` the batch's last cursor, `data:
  {"lines": [...]}` in the tail's line shape); a batch past 1 000 lines keeps the newest and goes
  out behind `event: gap` with `data: {}` (an EventSource dispatches no event with empty data). The
  heartbeat, every 15 s of a quiet log and on Linux also as the stream opens (the observer's frame,
  LV5c), is the comment `: heartbeat`. The session is checked at each batch and heartbeat: an ended session
  ends the stream. A stop of the service (or the closing of the address the stream came in on) ends
  it, the body complete: at once for a client that reads; for one that does not, the stop waits 20 s
  at most. The client resumes from its cursor. At most 4 streams a session (the
  gateway's traffic streams included) and 12 log streams a bff, counted in memory: past either
  is 429 `log-streams-full` before the source is touched; a closed stream frees its slot.

The failures: 401 `session-required` first; 404 `log-unknown`; the instance list's own (403
`session-not-administrator` ending the session, 503 `client-unavailable`, 502 `client-other`); 503
`log-unavailable` when the observer cannot be reached or has not answered whole (the stream: its
first frame) within 10 s (`OBSERVER_TIMEOUT`, longer than the observer's 5 s tail kill, so a slow
journal answers its partial, not a 503); 403 `session-not-administrator`, ending the session, when
the observer refuses the user as no member of `pai` (mid-stream too, at its 60 s re-check, which
ends the stream); 502 `client-other` for any other observer error, an unreadable frame, a close
before the answer is whole, the observer's 17th connection, closed at accept, included, or a frame
past the gather's caps on the tail and the download (at most 16 frames and 8 MiB of frames); on the
stream, 400 `log-bad-cursor` (also the observer's refusal of a cursor) and 429 `log-streams-full`.
The observer's detail is never in the body.

**On Windows the logs are files** and the observer reads them too (OW6a, `PLAN.md` step 54; run in this repository's tests over a real
pipe, not yet as the installed service): an instance's `llama-server@<id>.log`, or a Strata instance's
`strata@<id>.log`, by the engine its record names, and the manager's
`%ProgramData%\private-ai\logs\private-ai-manager.log` and the web's
`%ProgramData%\private-ai\web\private-ai-bff.log` (OW6b), and the gateway's
`%ProgramData%\private-ai\gateway\private-ai-gateway.log` (GW8f),
each with its `.previous.log`. The routes, the shapes, the bounds and the
session rules are the same, over `\\.\pipe\private-ai-observer`. The tail spans
the previous file then the current one, a Strata line's `time` the stamp its launcher wrote, every other line's `null` (it carries none), the lines
shown as on Linux (`pai_core::log_view`). The cursor is `<fileid>_<offset>[;d]`, both decimal: the
file's index from `GetFileInformationByHandle` (the inode on unix) and the offset after the last
complete line, `;d` when the read ended inside a debug line's body, so the next read drops its
continuation. The stream reads the file once a second; a file whose index changed, or that shrank,
is read from offset 0 behind `event: restarted` (`data: {}`). Each read holds at most 16 MiB (the
tail's backward read, a follow's read): a larger append is read in pieces, and a partial line longer
than 16 MiB is skipped, the cursor moving past it, the skip marked by `event: gap` as a cut batch
is. A missing file is waited on, since a restart moves it for a moment, but one missing for 5
minutes of consecutive polls ends the stream; a reconnect while it is gone is 404 `log-unknown`.
The observer's refusals of a file: both missing `log-unknown`, 404; one that cannot be read
`log-unavailable`, 503; a cursor it did not give out `log-bad-cursor`, 400. Of the frames of one read
only the last carries the cursor, so a stream lost between them repeats lines and misses none.

### The node's metrics

- **The live sample**, `GET /api/node/metrics` (`peeked`, polled): the observer's newest sample,
  `{"readAt", "gpus": [{"pci", "totalMib", "usedMib"} or {"pci", "reason"}], "ram": {"totalMib",
  "usedMib"}|null, "ramReason", "cpu": {"busyPermille"}|null, "cpuReason", "cpuTempC",
  "cpuTempReason", "ramTempC", "ramTempReason"}`, each `gpus` row also carrying `busyPermille`,
  `busyReason`, `tempC`, `tempReason`, `vramTempC`, `vramTempReason`, `readAt` the sample's
  UTC text, a source that was not read `null` beside its reason key (`ram-read-failed`,
  `cpu-read-failed`, `cpu-no-baseline` on the first sample of a run). In each sensor pair (busy per
  mille, temperatures in whole degrees Celsius) one is a number or a reason key and the other `null`:
  `busy-no-source`, `temperature-no-source`, `busy-read-failed`, `temperature-read-failed`,
  `card-idle` (the card sleeps or is left to sleep), `sensor-pending` (no read has finished yet, or
  an observer from before the sensors). Before the first sample every value is `null` and `gpus` is
  `[]`. A card is named by `pci`, which the page joins with
  `GET /api/node`'s rows. Bound 2 s, one frame.
- **The history**, `GET /api/node/metrics/history?range=<r>[&series=<name>][&poll=1]` (`current`,
  choosing a range is the user's act; with exactly `poll=1` `peeked`, so a refresh by itself keeps no
  session alive): `{"range", "step", "series": [{"name", "points": [{"t", "min", "avg", "max"} or
  null]}]}`, the series `cpu`, `ram`, `cpu-temp`, `ram-temp`, and per card `vram:<pci>`,
  `gpu:<pci>` (busy per mille), `gpu-temp:<pci>`, `vram-temp:<pci>`, `step` the tier's seconds, a `null` point a
  bucket with no sample, the figures as the observer wrote them. The query holds exactly one
  `range=`, one of `5m` (the finest tier's last 60 buckets, the last one still filling), `1h`, `4h`,
  `24h`, `7d`, `30d`, matched as it came (no percent-decoding), else
  400 `metrics-bad-range` with the observer not asked. `series=`, at most once, answers that series
  alone (an empty list when none is held): one of the names above, `<pci>` as the live rows print it,
  `%3A` read as `:` and nothing else decoded, else 400 `metrics-bad-series` with the observer not
  asked. Bound 10 s, at most 16 frames and 8 MiB of
  frames.

The failures: 401 `session-required` first; 503 `metrics-unavailable` when the connect fails or the
`done` frame has not come within the bound (frames without it do not extend it); 403
`session-not-administrator`, ending the session, when the observer refuses the user; 502
`client-other` for any other error frame, an unreadable frame, a close before `done`, or a frame past
the caps (a second frame for the live sample). On Windows the observer is reached over its named pipe,
and a pipe another account made in its name is asked nothing, 503 too. The error keys of
these routes (`log-unknown`, `log-unavailable`, `log-bad-cursor`, `log-streams-full`,
`metrics-unavailable`, `metrics-bad-range`, `metrics-bad-series`) are wire keys only: neither `checks.rs` nor the strings
files hold them.

## The session

`POST /api/session` takes `{"username": <text>, "password": <text>}` as `application/json` and asks
the authenticator (`session::Authenticator` in `crates/bff/src/session.rs`) on a blocking thread.
The shipped one, `SystemAuthenticator`, opens a client per check through the same `Connect` as the
bff's other routes and calls the manager's `Authenticate` (PAM service `private-ai` on Linux,
`LogonUserW` on Windows: "Through the manager" in
[crates/README.md](../README.md#through-the-manager-linux-windows)), which answers
only the bff's account: on Linux the uid of `private-ai-bff`, on Windows its service SID, so on a
shipped install the web service is the one that asks. The check has `SIGN_IN_TIMEOUT` (10 s) to
answer: a manager that cannot be reached, or does not answer by the bound, is 503
`session-unavailable` and records no lockout entry. A right password of a member of `pai` signs in,
a right password of a non-member is 403 `session-not-administrator`, the contract as built: it
confirms the password, so it is no credential failure and joins only the refusals' own lockout
counter. Under `PRIVATE_AI_DATA_ROOT` `connect` dials nothing, so a test never asks the real system.

**The Windows name is folded first** (SI3, `session::account_name`, compiled for Windows and tests only): `.\x` and `<COMPUTERNAME>\x` (ASCII case aside) are sent, checked, keyed and named as `x` when the rest is non-empty and holds no backslash and no `@`; anything else is kept as typed, so a UPN or `DOMAIN\x` keeps its own pair counters. Linux folds nothing.

| Status | Body | When |
| --- | --- | --- |
| 200 | `{"user"}`, the typed name: the authenticator's second answer (the group `pai`) gates the sign-in, it is not in the reply | Signed in; `Set-Cookie: pai_session=<id>; HttpOnly; SameSite=Strict; Path=/` |
| 400 | `{"key": "session-malformed", "args": []}` | Not JSON, another content type, `username` or `password` missing or not text, an empty `username` |
| 401 | `{"key": "session-bad-credentials", "args": []}` | No such account or the wrong password (not told apart); an empty password, refused without asking |
| 403 | `{"key": "session-not-administrator", "args": []}` | The password was right, the account is not a member of `pai`. The refusal confirms the password, so it never joins the bad-password counter, only the refusals' own 5 |
| 429 | `{"key": "session-too-many-attempts", "args": [<seconds left>]}` | 5 bad passwords, and separately 5 right-password refusals, for one (typed user in lowercase, client address) each lock that pair for 60 s from their 5th within a 60 s window; the lock is read before the manager is asked, so a locked pair never reaches it. A sign-in still being checked counts toward both, so guesses sent at once cannot overrun the limit. Beside it, per client address over every user name (`ADDRESS_MAX`, 10): 10 in 60 s of 401s, 403s and checks in flight together lock every name from that address, the next answered 429 with the seconds until the oldest leaves, before any pair entry is created; a success clears its pair, never the address, and a 429 counts nothing; a 503 counts nothing only when its check never started or ended unavailable or in a panic |
| 503 | `{"key": "session-unavailable", "args": []}` | No manager to reach, no answer within `SIGN_IN_TIMEOUT`, or no random id could be drawn; a check that never started, or ended unavailable, records nothing, while a check started before the bound still counts its 401 or 403 at its end, and the check thread of a manager that is slow keeps running after the answer. A check waits for one of the 8 places that run at once (`CHECKS`, a semaphore in `Sessions`) within the same bound and, if none frees, never starts. A hung manager keeps the places, and the pair and address slots of its started checks, until it restarts: then a sign-in can answer 429 (that pair at 5, that address at 10), and every other one is this 503 with no thread started |

- **The cookie** carries an opaque id: 32 bytes from the OS's random source (the `getrandom` crate,
  since std has no stable one) in hex. No `Secure` while the bff serves plain HTTP (a
  browser would not send it back over `http`), no `Domain`: the browser binds the cookie to the host
  that set it, never to a port, so a rebinding to another host carries no session, and a move to
  another port on the same host keeps it ([above](#running-it)). The password is neither kept nor
  sent back.
- **`GET` and `DELETE /api/session`** answer 401 `{"key": "session-required", "args": []}` with no
  cookie, an unknown id or an expired one. `DELETE` ends the session (a replayed id is refused) and
  clears the cookie (`Max-Age=0`); the user's other sessions stay.
- **A session ends after the idle limit without a request that uses it**: 30 minutes by default,
  `[Bff] SessionIdle` of `bff.ini` in whole minutes, 15 to 1440, read at each judgement of a session
  (no restart). A shorter limit ends the sessions already idle past it, a longer one revives none, a
  refused line means 30 (one note in the journal per change), a file that cannot be read keeps the
  last figure. Each use moves the deadline,
  apart from the five reads a page polls (`GET /api/version`, `GET /api/node`, `GET /api/instances`,
  `GET /api/instances/{id}/boot` and `GET /api/downloads`): those read the session as a gate and leave the deadline where it
  was (`Sessions::peek` in `crates/bff/src/session.rs`), so a page kept open by those calls alone
  signs itself out at the limit. The log and traffic streams, `/api/gateway/routes` and the `poll=1`
  reads leave it too. A window that follows a log, or the live traffic window with Live updates on,
  renews the session itself; a speed history window does not.
- **In memory only**: a restart of the bff signs everyone out. The lockout reads the client's
  address from the connection (`serve.rs` serves `into_make_service_with_connect_info`).
- The time comes from a clock handed to `router_with_session` (`Instant::now` in the service), so
  the tests move it; `SIGN_IN_TIMEOUT` reaches the same seam (`session::routes_with_sign_in_timeout`
  takes a bound of its own).

## The server file of an instance

`GET /api/instances/{id}/server` (`crates/bff/src/server.rs`) first needs a session: with no cookie,
or an unknown or expired one, it answers 401 `{"key": "session-required", "args": []}` and does not
connect to the manager. `PUT` of the same path saves it ([below](#saving-the-server-file)). The file
is the server profile the record names for the instance, `server@<server_profile>.ini`
(`profile_file`): the route asks `Instances()` before any file and never opens one named after the id,
so an id the record does not list, and a section naming no profile, are 404 with nothing read. The
shipped record has `[default]` with `ServerProfile = default` (the re-key of the id migration, M8, installed on this
Linux node 2026-12-03 and on a real Windows machine 2026-12-24, renames it), so the shipped instance's file is
`server@default.ini`, and a save there is judged as a profile in use (a `server@<x>.ini` no
section names as its profile is a spare profile, judged against nothing,
[crates/README.md](../README.md#through-the-manager-linux-windows)).
Then it asks the manager for `ReadFileAs` of that name naming the
session's user, through the same connect and 5 s timeout as `/api/instances` (3de9283): the route
connects as `Sessions::current`, never a name taken from the request. The manager answers a
principal for the bff's account alone, checks that user's membership of `pai` at every call (its own
lookup, never polkit, never a cached answer) and never withholds a principal's read
("Through the manager" in
[crates/README.md](../README.md#through-the-manager-linux-windows)). So on a shipped
install the read is no longer refused for the bff's own account, which has no right of its own: the
right is the pair (the bff's account, a current `pai` member). The bff keeps no role per session and
withholds nothing on its own: every session is a member of the group `pai`, sign-in refuses anyone
else 403. The API key stays the manager's to keep: it withholds it from a reader allowed `control`
but not `configure`, and the bff nulls the key and marks it withheld exactly when the manager's read
says so, even when the text it sent still names a key (`server.rs` `document`); on this route the
read arrives unwithheld. **When the manager refuses that user**, typically one removed from `pai`
since signing in, the route answers 403 `session-not-administrator` (5f0d405: the sign-in's key for
the same fact, so the web UI tells an ended session from a live one without a second read) and the
bff ends the session
(`Sessions::end`, shared with sign-out): the same cookie is then 401 `session-required`, so the page
signs out at its next call. Only the manager's refusal ends a session: an unavailable or slow
manager, an unknown instance and every other failure keep it, being the bff's news and not a refusal
of the user. The manager records every guarded call, this one included: the action, the target, the
caller, the principal and the outcome, never a password and never the file's contents (the same
guide).

| Status | Body | When |
| --- | --- | --- |
| 200 | `{"revision", "values", "defaults", "limits", "interfaces"}`, and `"withheld"` when the manager's read reported a value withheld | The file was read. A principal's read is never withheld, so on this route `"withheld"` is absent and `OpencodeApiKey` carries the saved key |
| 401 | `{"key": "session-required", "args": []}` | No session |
| 403 | `{"key": "session-not-administrator", "args": []}` | The manager refused the read as this user (a member of `pai` at sign-in, removed since): the session ends, so the same cookie answers 401 from then on. A read gated by a session whose connect carries no principal (the instances list, `GET boot`) answers the same refusal 502 `client-not-authorized` and ends nothing: the refusal is of the bff's account, not of the signed-in user |
| 404 | `{"key": "client-no-instance", "args": []}` | The record names no server profile for the id (`profile_file`, nothing read), the manager says no such instance or refuses the id, or there is no such file (`NoInstance`, `BadFileName`, `InvalidId`) |
| 503 | `{"key": "client-unavailable", "args": []}` | No manager to reach, or no answer within 5 s |
| 502 | `{"key": "client-other", "args": []}` | Any other failure, never with the manager's detail: a manager built before the `As` methods, which refuses `ReadFileAs`, lands here |

- **`values`**: the 23 `[Server]` keys of `FIELDS` (`crates/bff/src/server.rs`) by INI name, read as
  `pai` reads the file (`server_cfg::from_text`): a number, `true`/`false` or a string,
  `null` when unset or unreadable (`Port = abc`). `CudaAllreduce` is normalized to lowercase;
  `CudaDisableGraphs`, `AttnRotDisable` and `RocprofAttach` are `false` when absent;
  `RocblasUseHipblaslt` is `"on"`, `"off"` or `null`. `MoeCacheDirectIo` (36a, cf299bd3) is `true`, `false` or `null`, `null` the key the file does not set (llama.cpp decides; the save writes no line for it). `RocmHostMemoryGtt` (GT1, 074b1a5) is `true`,
  `false` or `null`, and `null` is its own state, not a stand-in for a default: the file names no key
  and the launch exports the GTT pair, the on state
  (`server_cfg::rocm_host_memory_gtt`, `launch::env_vars`). `Devices` is the file's GPU list in one string
  (`ROCm0,ROCm1`, the order `--device` takes, or `none`), `null` when the file names no key: every GPU
  of the node. `Tags` is always a list of strings, `[]` when
  the file has no key. `OpencodeApiKey` is `null` exactly when the
  manager's read reported the key withheld, the key in the file's text included.
- **`withheld`**: `["OpencodeApiKey"]` exactly when the manager's read reported the key withheld, so
  the web UI can say a key is saved without showing it; absent otherwise, and on this route always
  absent: the manager never withholds a principal's read. The bff never withholds on its own: every
  session is a `pai` member, it keeps no role per session.
- **`defaults`**: `Port` `server_cfg::DEFAULT_PORT`, `ModelsMax` and `ModelsMemoryMargin`
  `server_cfg::DEFAULT_MODELS_MAX` and `DEFAULT_MODELS_MEMORY_MARGIN` (the server page uses
  the same), `OpencodeBaseUrl` the URL derived from the saved `Hostname` and `Port` even when the file
  overrides it, no `ModelsDir` (the folder is the node's), `StateDir` the instance's own folder
  (`paths::instance_state_dir()` joined with the id), never the bff account's.
- **`limits`**: `[min, max]` of `Port`, `ModelsMax` and `ModelsMemoryMargin` as the manager checks
  them (`checks::server_int_range`), and of `Threads` and `ThreadsBatch` 1 to the logical CPU count
  of the machine this service runs on (`server.rs` `own_cpu_count`, `available_parallelism`; a host
  answering nothing is 1). The two saves cap those fields at the same count (`available_parallelism`
  in `server.rs` `save` and `server_profiles.rs` `save`). That count is the bff's own, not the
  node's: the server reads ask the manager no device list (a1a3458), because `Devices` can start the
  engine's probe and these reads keep the 5 s bound, so the node's `cpuThreads`
  ([above](#the-node)) is not read here. The Server form reading it is R5, open work in
  [PLAN.md](../../PLAN.md).
- **`interfaces`**: `net_ifaces::interfaces()` as `[{"value", "label"}]`.
- **`revision`**: a keyed SipHash-2-4 of the file's text, printed as 16 hex digits (`server.rs`):
   the key is a 16-byte secret drawn from the OS's random source at each bff start (`lib.rs`
   `try_router`). The same text through one bff run gives the same revision, any other text (a
   comment, the API key, included) gives another; a change detector, not an oracle: with a revision
   and not the file nobody can check a guess about its text. A bff start draws a new secret, so
   every open form is stale after it and reloads once.

### Saving the server file

`PUT /api/instances/{id}/server` (`server.rs` `save`) is the Server form's save, as the signed-in
user. The body is `{"revision", "values"}`: the revision the GET answered and the 21 typed values, `Tags` a list of
strings. A `ModelsDir` in the values is ignored and the save drops that line: the node's folder is `manager.ini`'s
([crates/README.md](../README.md#through-the-manager-linux-windows)), not a profile's.
The body becomes the file's text through the one fields table the GET reads with, and passes
`pai_core::server_cfg::check` with this machine's CPU count, all before any manager is connected
to: a body that is not that JSON, or a value of the wrong type, is 400 `server-malformed`; a check
refusal is 422 `{"key", "args", "field"}`, `field` the INI key the form marks. A body over
`origin::MAX_BODY` (64 KiB) is refused by the extractor layer in front of the whole router:
413 `payload-too-large`, which the handler answers after the session check: with no session it is
401 whatever the body. `Devices` is judged by the shape of its list
only, never against the node's device list (`checks::device_list`): `ROCm0, ROCm1` is 422
`device-bad-name` with args `["Devices", " ROCm1"]` and field `Devices`, and nothing is written,
while an id the node has no GPU for (`ROCm7`) is taken, the instance that names it failing to start.
`Devices` is one of the free-text server keys (`checks::SERVER_TEXT_KEYS`), so a `;` or a `#` in the
list is the marker refusal and not the list's: 422 `comment-markers` with args `["Devices"]` and
field `Devices`, the shape rule never seeing a marker (its `ROCm0;x` is one entry of the right
shape) while the INI reader cuts the value at the marker, so the file would reload as `ROCm0`, GPUs
nobody typed. A `null` `Devices`, like a blank, is no key in the file: every GPU. The body's `values` is
read by key and the whole file is re-rendered (`server.rs` `body_to_file`), so a key the body does not
list is written as the file's commented hint. `RocmHostMemoryGtt` has a control on the page: the **Host memory as GTT** checkbox in the SDK tuning card's ROCm subgroup (GT2, edb7882), reading checked when the file names no key (`fe/src/ServerForm.tsx`), so a save writes the bool it shows and a file that named no key lands `RocmHostMemoryGtt = true`: the CLI's `server set --rocm-host-memory-gtt default` is the only way back to no line. A key the page does not show, `Tags` among them, is carried through untouched, the body being the values the read returned with the form's edits over them (`fe/src/ServerForm.tsx` `merged`).

The file is then read as the session's user (the record's file, as the read resolves it), its text hashed with the run's secret and compared
with the sent revision, and written through the manager's `WriteFileIfAs`, which accepts only while
the file still holds exactly the text read: a write that lands between the read and the write is
refused by the manager, answered with the same 409, and nothing is written. The read, the write and
the status that answers `running` are three calls of one connect, and the whole save runs under the
write's own limit: `WRITE_TIMEOUT`, 15 s (`lib.rs`), an estimate that a measured save's figure will
replace. The reads of the router keep the 5 s `MANAGER_TIMEOUT`, the device list ([below](#the-node)) the
one read on a longer bound. The reply is 200
`{"revision", "running"}`: the revision of the text the write put in the file, its `Name` line kept, and whether the instance's
process runs (`active` or `activating`); a status read that fails after a write that succeeded
answers `running: true`. The 503, the 504 and the 200 of a call nobody waited for turn on one fact:
while the write was never asked, a time limit that runs out or a stream that dies is 503
`client-unavailable` and the file is what it was; from the moment the write was sent its outcome is
unknown and the answer is 504 `client-timeout`; once the write landed the save is done, so a limit
that runs out on the status read that follows is the save's 200 with `running` true, the safe answer
for a state the bff cannot read: a 504 there tells the user to look at the server and decide
whether the file is saved, when the bff knows it is. A time limit does not stop the blocking task:
the handler and that task share one atomic (Idle, Asked, Done, Cancelled in `server.rs`) and settle
that fact with a compare and exchange, so a task parked in the connect or the read finds the state
Cancelled and never writes, a handler that finds the state Asked answers 504, and one that finds it
Done answers the 200.

| Status | Body | When |
| --- | --- | --- |
| 200 | `{"revision", "running"}` | The file was written; `running` is whether the instance's process runs, and `true` when the status read failed, or the limit ran out after the write landed, that state being one the bff cannot read |
| 400 | `{"key": "server-malformed", "args": []}` | Not JSON, another content type, `revision` missing or not text, a value of the wrong type; the manager is not connected to |
| 401 | `{"key": "session-required", "args": []}` | No session; the manager is not connected to |
| 403 | `{"key": "session-not-administrator", "args": []}` | The manager refused the connect, the read or the write as this user: the session ends, as the read's 403 (a status it refuses after the write is not a failure: 200, `running: true`) |
| 404 | `{"key": "client-no-instance", "args": []}` | No such file, or the manager says no such instance or refuses the id |
| 409 | `{"key": "server-changed-elsewhere", "args": []}` | The file is not the one the form read: the sent revision does not match the read text, or the manager's compare and swap found it changed. Nothing is written, the session stays signed in |
| 413 | `{"key": "payload-too-large", "args": []}` | A body over 64 KiB, by the extractor, answered after the session check (no session is 401 whatever the body) and before the manager is connected to |
| 422 | `{"key", "args", "field"}` | A value the checks refused: the bff's own (`server_cfg::check`, this machine's CPU count included), the manager's content check (`Invalid`), `client-address-in-use` (`field: "Port"`, its `args` naming who holds the address: the other instance, or `private-ai-bff`) or `client-unresolvable-host` (`field: "Hostname"`); the manager's detail stays out of the body. A tags list the rule refuses is 422 `server-bad-tags` with `field: "tags"` (the form's control, lowercase, the only key not spelled as the INI writes it): the rule is `checks::tags_rule`, run by `server_cfg::check` on the body's list. Since 5fb7b0e the manager judges `Devices` at this write too, when an instance runs the profile and the save changes the key: a model profile of that instance that fits the cards named today and not the new ones is 422 `model-profile-over-memory` `[profile, instance, needed MiB, available MiB]`, nothing written, with `field` the model profile's id (`field_of` reads `args[0]`, and the server form has no control for it) |
| 503 | `{"key": "client-unavailable", "args": []}` | No manager reached and the write was never asked: the file is what it was |
| 504 | `{"key": "client-timeout", "args": []}` | The write was asked and its outcome is unknown: a time limit that ran out at the write, or a manager lost at the write. A limit that runs out after the write landed is the 200 above |
| 502 | `{"key": "client-other", "args": []}` | Any other failure. By the code a manager built before `WriteFileIf` answers that call with a refused frame that ends the connection, so it lands here: type-checked only, never run |

## Profile names

Each profile has a display name: the `Name` line of a server or instance profile's file, `display-name` of a
model profile's section (`pai_core::profile_ids`). The bff reads it as `name` (`crates/bff/src/names.rs`):
- Each row and page of the three pools carries `name`, read from the manager's `ProfileNames` as the
  signed-in user, on the route's own connect and within its 5 s bound. It is the id when the names do not
  hold that profile, and `null` when the names read fails or runs late. Only a refusal of the user is
  the route's 403, and it ends the session.
- `GET /api/profiles/names` answers `{"server", "instance", "model"}`, each `{id: name}`, in one call.
  Its failures are answered as the pools' reads are: 401 with no session, 403 `session-not-administrator`,
  503 `client-unavailable` and 502 `client-other`.
- A rename is `PUT .../{id}/name` with `{"name"}` only (the three rows of the route table). A create by
  name sends `name` in place of `id`, and the manager draws the id.
- A taken or refused name, of a rename or a create by name, is the same for the three kinds
  (`names::name_refusal`): 409 `profile-name-taken`, or `model-profile-name-taken` for a model profile, and
  422 `profile-bad-name`, or `invalid-model-profile-id` for a model profile. Each is
  `{"key", "args", "field": "name"}`. An id-form create keeps its own answers, with no `field: "name"`.

## The server profile pool

`GET`/`POST /api/profiles/server` and `GET`/`PUT`/`DELETE /api/profiles/server/{id}`
(`crates/bff/src/server_profiles.rs`, b535304, `ARCHITECTURE.md`'s slice 14): the node's server
profiles, the `server@<id>.ini` files of the engine's config directory, listed, created, read, saved
and deleted. The `{id}` is a profile's own name, and the engine is always `llama.cpp`
(`ENGINE_LLAMA_CPP`), the node's one engine: the create takes it in the body and refuses any other. The
instance's Server route is unchanged ([above](#the-server-file-of-an-instance)): the instance page
names the profile the record gives it and links to its page (17a.10), and the pool is served as two
pages, the list and the profile's own (098c177, 17a and 17b: `fe/src/ServerProfiles.tsx`,
`fe/src/ServerProfilePage.tsx`, [above](#the-web-ui-fe)).

All five sit behind sign-in: with no live session each answers 401 `session-required`, connecting to no
manager, and each reads the session with `Sessions::current`, so every one of them moves the idle
deadline, unlike the five polled reads ([above](#the-session)). The list asks nothing of who it acts
for: `ServerProfiles()` is answered to any caller, as `Instances` is, so the connect carries no
principal and the bff's own account asks, the session being the whole gate. The create, the delete, the
document and the save go as the `As` forms naming the signed-in user, the manager re-checking their
membership of `pai` at every call, so a refusal of that user is 403 `session-not-administrator` and ends
the session, as on the instance's Server read. The create and the delete are the manager's `configure`
writes, and its own rules for them, what file it writes and with what mode and group, when a name is
taken, when a profile is in use and what a record it cannot read answers, are "Through the manager" in
[crates/README.md](../README.md#through-the-manager-linux-windows).

### The list

`GET /api/profiles/server` answers the manager's rows in its order, sorted by id. A file whose name the
id rule refuses is no row, the list being of files; a file that cannot be read answers port 0 and no
tags, the answer the manager gives for a profile whose file is missing, and fails nothing. A row
carries the port and the `[Server]` tags and nothing else of the file, so a key it holds, its API key
included, stays behind a read of it.

| Status | Body | When |
| --- | --- | --- |
| 200 | the rows, `[]` when the engine's directory holds no profile | the read answered |
| 401 | `session-required` | no session, the manager not connected to |
| 403 | `session-not-administrator` | the manager refused the call, and the session ends. `ServerProfiles` is answered to any caller, so on today's manager only a refusal of the bff's own account reaches this |
| 503 | `client-unavailable` | no manager, or no full answer within 5 s |
| 502 | `client-other` | anything else, never the manager's detail |

Each row also carries `usedBy`, the instance profiles whose section names the profile, in the pool's
own order: no verb answers that, the bff reads the instance profile pool as the signed-in user on the
same connect and pairs the two (IP4g, IP8 c828957d). A pool that cannot be read leaves every row
answering `[]`, the rows being a line the pages can live without; a refusal of the signed-in user is
the 403 above and ends the session. The document of one profile answers `usedBy` the same way, beside
`instance`.

### The create

`POST /api/profiles/server` takes `{"engine", "id", "port"}` and answers 201 `{"id"}`; `{"engine", "name"}`
is a create by name, the manager drawing the id ([above](#profile-names)). The body is read
before anything is asked, so a body nothing can be made of reaches no manager: not `application/json`,
not read, `engine` or `id` not text, or a `port` that is no whole number, is 400
`server-profile-malformed`; a body with no `port` and one with `port: null` are both the file with no
`Port` key. A body over 64 KiB is the extractor's 413, after the session check. The bff then applies
the rules itself and the manager applies them again, being the writer: an engine other than `llama.cpp`
is 422 `unknown-engine` (`field: "engine"`); a name the instance-id rule refuses is 422
`server-profile-bad-id` (`field: "id"`: 1 to 32 of `a-z`, `0-9` and `-`, starting with a letter or a
digit); a port outside `checks::server_int_range("Port")` is 422 `not-whole-number-in-range`
(`field: "port"`, its args the key, the text and the two edges). A name already there is 409
`client-server-profile-exists` `[id]`, and the session lives on. A manager that is unreachable, or a 15 s that runs
out before the call is handed over, is 503 `client-unavailable`, nothing written. A 15 s that runs out
after it, or a manager lost after it, is 504 `client-timeout` with the outcome unknown and the session
kept: a retried create is then 409, which is how the ambiguity shows.

With `from` (brief 26 CP.0, CP2 1724495d) the new profile is a copy of `server@<from>.ini`: one
`CopyServerProfile` verb, no read, so the source's `OpencodeApiKey` never crosses the bff, and a `port`
of the body is checked and then lost with the copy. A source the engine has not got is 422
`no-server-profile-named` (`field: "from"`), where the create's own 404 names the NEW profile, and the
success answer is the create's 201.

### The document and the save

`GET /api/profiles/server/{id}` is today's Server document of the profile's own file, with the fields
[above](#the-server-file-of-an-instance) and `instance`: the id of the instance whose record names the
profile, `null` when no section does. Two differences from the instance's document: `defaults.StateDir`
is the folder of the instance that runs the profile and `null` for a profile none runs, the folder
belonging to whichever instance runs it; and a name the manager refuses (`BadFileName`, `InvalidId`)
and a file that is not there are 404 `client-no-server-profile` `[id]`, where the instance route
answers `client-no-instance`. The file and the record are two calls of one connect made as the
session's user, so a record the manager cannot read answers the record's own failure, never
`instance: null`, which would offer the delete of a profile that is in use. The read is a principal's
read, as on the instance route, so `withheld` is absent and `OpencodeApiKey` carries the saved key.

`PUT /api/profiles/server/{id}` is the same form save as the instance's
([above](#saving-the-server-file)): the same `{"revision", "values"}` body, the same fields table and
checks, the same compare-and-swap write, the same 400, 409, 413, 422, 503, 504 and 502, and the same
200 of a call nobody waited for. It answers `{"revision", "running"}`, `running` being the state of the
instance that uses the profile: `false` for a profile none runs, with no state asked, and `true`
whenever the state cannot be read, the safe answer, which covers a record read that fails once the
write has landed (the write done, no instance named). The address check follows the profile as it
does there: in use, the port judged against the profiles the other instances run and against the web
service's address (`[Bff] Bind` and `Port`, or `Listen`); unused, judged against nothing.

### The delete

`DELETE /api/profiles/server/{id}` answers 204 with no body once the manager removed the file. A
profile a section of `instances.ini` names is 409 `client-server-profile-in-use` `[profile, instance]`
and the file stays; no such profile is 404 `client-no-server-profile` `[id]`; a record the manager
cannot read is 502 `client-other`, never the "unused" answer, so a profile a running instance reads is
never removed on a record read failure. The 503 and 504 are the create's. A retried delete after a
504 is 404.

## The model profile routes

`GET /api/profiles/model` (`crates/bff/src/model_profiles.rs`) and `GET` and
`PUT /api/profiles/model/{id}/document` (`crates/bff/src/model_document.rs`; the third of the page's
reads, the model's facts `GET /api/profiles/model/{id}/model-info`, [below](#the-model-info); the
create and the delete, 76163d1, [below](#the-create-and-the-delete); `PLAN.md` step 10 items 11, 11b,
11c and 11e, step 32, the designs "The switch on and off (item 11b)" and "Saving a preset from the web"
in `ARCHITECTURE.md`):
the Model profiles page's list, the read, the save and the delete of one model profile, and
the model source a save carries. Since IP5 (0d855368) the web UI has no on/off switch and the page owns no
placement key, so the save carries no placement key ([below](#the-save)). IP4f (3a378163) retired the
switch route with the association routes: a model profile is on for an instance when an instance
profile's entry lists it, and its delete is refused while one does ([below](#the-create-and-the-delete)).
All of them are behind
sign-in and all of them ask `private-ai-manager` on **one connect as the signed-in user**, so it is
that user's own membership of `pai`, re-checked by the
manager at the call, that answers: 401 `session-required` with no session (the manager is not
connected to, nothing is written), 403 `session-not-administrator` and the end of the session when
the manager refuses that user. The list reads the instance profile pool on the same connect, for each
row's `usedBy` ([below](#the-instance-profile-pool)), and the save reports the manager's own answer of
its write, the instances left running and the ones left unfitted.

A model profile is its record, a section of `model-profiles.ini` (the name and the neutral values),
and one form per engine, a section of `models.ini` (llama.cpp) or `strata/models.ini` (Strata). A node
not yet migrated has no `model-profiles.ini`: the same shapes are then built from the two engine pools
alone. They are in the engine's config directory
(`paths::engine_config_dir`: `/etc/llama.cpp/` on Linux, `%ProgramData%\llama.cpp\config\` on Windows),
`models.ini` being the file `pai model-profile` reads and the one llama-server reads the
sections of. The manager's start folds the switched-off pool of an earlier install into it and
removes `models.ini.disabled`, and a write of that name is refused as a name it does not serve (IP7f,
1724495d): the bff's list still reads the file, whose sections land after the others as switched-off
rows, and on a migrated node there are none. The file names are constants in the code:
the `{id}` of the URL is a section name, matched in any letter case, never a path.

### The list

One row per profile, never llama-server's global `[*]`:
`[{"id", "name", "model", "usedBy", "tags", "engines"}]`.

- `id` as the file spells it; `name` the display name ([above](#profile-names)).
- `engines` is one `{"id", "available"}` per form the profile has, llama.cpp first; `available` is true
  for llama.cpp and, for Strata, whether Strata is installed (the engines of `GET /api/engines`), so a
  Strata form of an uninstalled Strata is listed with it false (98.10, `strata_rows`). A Strata pool
  that cannot be read leaves its rows out; a refusal of the user still fails the list.
- On a migrated node a profile with a form on both engines is one row (`model_document::join_rows`), and
  a record section with no form is a row with `engines` `[]`. On a node not migrated every row has one
  engine.
- `model` is the llama.cpp form's `model` key as the file holds it, else the Strata form's `native`, else
  its `pack`, with no path resolution and no existence check, else `""`: every row carries a string.
- **`usedBy`** (IP4e, answered by IP8 c828957d) is the ids of the instance profiles whose entry
  sections list this model, in the pool's own order: no verb answers it, the bff reads the instance
  profile pool on the same connect and looks at each profile's entries ([below](#the-instance-profile-pool)).
  A model profile no instance profile lists carries `[]`. The pool is read as the signed-in user, so a
  refusal of that user is the 403 below, and a pool that cannot be read fails the list, never answering
  rows with an empty `usedBy`, which would tell the page that nothing serves the model.
- The order the list answers: `models.ini`'s sections, then the retired `models.ini.disabled`'s (an id in
  both listed once, with the `models.ini` copy), then Strata's rows that joined none, then the record's
  sections with no form. The web UI does not sort.
- llama-server's global `[*]` is not a model profile, it is the defaults every model profile starts from, so it is
  never a row, in either file, and the sections beside it keep their place.
- A missing file is an empty group, not an error: no `models.ini` answers `[]`.
- **What the page makes of it** (IP5, 0d855368): the Models list has no on/off switch, and its Used by cell reads
  the row's `usedBy`, an array of instance profile ids. Its delete minus acts on a row with an empty
  `usedBy`: the bff's delete is the one that refuses a listed profile ([below](#the-create-and-the-delete)).

| Status | Body | When |
| --- | --- | --- |
| 200 | the rows, `[]` when there is no model profile | the read answered |
| 401 | `session-required` | no session, the manager not asked |
| 403 | `session-not-administrator` | the manager refused the call for that user; the session ends |
| 503 | `client-unavailable` | no manager, or one that outlives the bff's 5 s read deadline |
| 502 | `client-other` | anything else, never the manager's detail: among them an instance profile pool the manager answers as unreadable |

### The switch

**Retired**: IP4f (3a378163) removed `PUT /api/profiles/model/{id}/enabled` with the association routes
(`ARCHITECTURE.md`'s IP4). A model profile is on for an instance when an instance profile's entry lists
it ([below](#the-instance-profile-pool)), so no route moves a profile between files, and the manager's
start folds an earlier install's switched-off pool into `models.ini` and refuses a write of
`models.ini.disabled` as a name it does not serve (IP7f, 1724495d). `pai model-profile enable` and
`disable` refuse under the manager with `model-profile-switch-retired`, which points at taking the
model out of the instance profile; macOS, where `pai` runs the engine itself, keeps the
per-user pair of files and the switch.

### The create and the delete

`POST /api/profiles/model` and `DELETE /api/profiles/model/{id}` (`model_profiles.rs` `create` and
`remove`, 76163d1, slice MP2; the design "(3) The bff routes" in `ARCHITECTURE.md`) call the manager's
`CreateModelProfileAs` and `DeleteModelProfileAs` (823a7c3: [crates/README.md](../README.md#through-the-manager-linux-windows))
on one connect as the signed-in user, under the write's 15 s (`WRITE_TIMEOUT`). The create is the Models
list's **New model profile** form (22C1, 22C2, `fe/src/NewModelProfile.tsx`); the delete is the minus on
the profile's row in the Models list and the
**Delete** in the page's Save bar (22D, e1eea89, 28a028f, 22D4 eb042d8,
[above](#the-web-ui-fe)). The session rules are the pool's: 401 `session-required` with no
session and the manager not connected to; 403 `session-not-administrator` ending the session; 503
`client-unavailable` with no manager or a 15 s that ran out before the call was handed over, nothing
written; 504 `client-timeout` for a 15 s that ran out after it or a manager lost after it, the outcome
unknown and the session kept; 502 `client-other` for anything else.

The create takes `{"id", "from"}` (a copy of the pool's model profile `from`) or `{"id", "values"}`, or the
same with `name` in place of `id` (a create by name, [above](#profile-names)),
`values` being `{"model"}` or `{"hf-repo"}` with an optional `"hf-file"`, and answers 201 `{"id"}`. The
new section lands at the end of `models.ini`, and no instance profile lists it, so it joins no
instance's render and the list shows it with an empty `usedBy`; a copy leaves out the keys of the entry
(`checks::PLACEMENT_KEYS`), which belong to the instance profile that lists the model. Each text is
trimmed of spaces and tabs at the ends. The bff checks only the shape: a body that is not JSON of the
right type, a field beside the three, both or neither of `from` and `values`, a `values` key outside
its three or in another combination, a non-string, an empty text or a control
character other than a tab is 400 `model-profiles-malformed`, the manager not asked; a body too large
is 413 `payload-too-large`. Every other rule is the manager's: 409 `model-profile-name-taken` `[id]`
with no `field`; 422 `{"key", "args", "field"}` for the rest, `field` being `id` for
`invalid-model-profile-id`, `from` for `no-model-profile-named`, `values` for
`model-profile-no-model` and `model-profile-bad-source`, and the key itself for `comment-markers` and
for `model-profile-placement-key` (a key of the entry among the `values`, IP4f).

The delete answers 204 with no body. The manager judges it on the state under its lock: 404
`no-model-profile-named` `[id]` for a name `models.ini` does not hold; 409 `model-profile-assigned`
`[id, "<a>, <b>"]` for a model an instance profile's entry lists, the args the profile ids sorted
(IP4f: the guard reads the pool, the retired `model-profile-enabled` of the switch is gone); any other
refusal 422 with its key and args. A retried create after a 504 is
the 409 and a retried delete the 404, which is how the ambiguity shows. The page's rule is one thing since
IP5 (0d855368, `fe/src/modelProfileDelete.ts`): a model profile an instance profile lists is not deletable,
`usedBy` being that list, and `fe/src/RowDelete.tsx` reads 409 `model-profile-assigned` as the refusal that
keeps it.
Tests:
`crates/bff/tests/model_profile_create.rs`.

### The delete with its files

`GET /api/profiles/model/{id}/files` and `DELETE /api/profiles/model/{id}?files=<roles>` (`model_profiles.rs`
`linked_files` and `remove_files`, 1e1ef047, CM6, brief 48 section 4) call the manager's `LinkedFilesAs` and
`DeleteModelProfileWithFilesAs` on one connect as the signed-in user: the list under the read's 5 s, the delete
under the write's 15 s. The session rules are the create's ([above](#the-create-and-the-delete)): 401
`session-required` with no session, 403 `session-not-administrator` ending it, 503, 504 and 502 as the pool's.

**The list** answers `{"files"}` in the role order `model`, `mmproj`, `draft`, `ple`, only the files that exist (a `ple` comma list gives one row per path). Each
row has its `role`, its `path` (the first shard, as the profile writes it), its `shards` (how many files the
delete removes), its `size` (their bytes together), its `usedBy` (the other profiles linking any of them, `[]`
when none) and `deletable`, false for a file outside the models folder's four subfolders, which the delete
keeps. An unknown id is 404 `no-model-profile-named` `[id]`; any other keyed refusal of the manager is 422 with
its key.

**The delete** takes `files` as a comma-separated list of `model`, `mmproj`, `draft` and `ple`, each at most once. Any
other query (none, an empty, repeated or unknown word, a second parameter) is 400 `model-profiles-malformed`,
the manager not asked. `even_if_shared` is always false: a file another profile still links stops the delete
with 409 `model-profile-file-shared` `[path, profile...]` (one value per other profile, never joined), nothing removed. A listed profile is 409 `model-profile-assigned`
as the plain delete's ([above](#the-create-and-the-delete)). Without `files` the delete is the plain one, 204.
With it, 200 `{"running", "notConverged", "removed", "kept", "failed", "outside", "strataKept"}`: `running` and
`notConverged` are empty, since a profile no instance profile lists is the only one it deletes; `removed` is
`{path, size}` rows, `kept` `{path, usedBy}` rows, `failed` `{path}` rows (the path alone, the error not
carried), `outside` the paths of the files outside the four subfolders and `strataKept` the paths of the files a Strata model profile names (S8d8). Those are kept and never removed nor refused, distinct from the in-use `kept`: a split model's named shard is listed there while its unnamed shards follow the usual rules. A write that ran out of its 15 s
after it was handed over is 504 `client-timeout`, its outcome unknown; before, 503 `client-unavailable`.

Tests: `crates/bff/tests/model_profile_files.rs` (the list and the delete with files) and
`crates/bff/tests/model_profile_origin.rs` (the document's `origin`).

### The model profile page

`GET /api/profiles/model/{id}/document` (`model_document.rs` `read`) is the read of one model profile
across the engines: `#/profiles/model/<id>` reads it (`fe/src/ModelProfilePage.tsx`, reached from the
model profiles table's id link), and so does the instance profile's entry page. The earlier per-engine
`GET` and `PUT /api/profiles/model/{id}` are **retired** (NB8c): both are a bare 405, the manager not
asked, the path serving `DELETE` alone.

One connect as the session's user under the reads' 5 s `MANAGER_TIMEOUT`, reading the record, both pools,
the tags and the instance profiles. The `{id}` is matched in any letter case and answered as the first
file that holds it spells it (the record, `models.ini`, then `strata/models.ini`). The retired
`models.ini.disabled` is not read here. The fields:

- `id`, `name` ([above](#profile-names)).
- `values`: the record's neutral keys only (`NEUTRAL_KEYS` less the name), in the neutral spelling; on a
  node not migrated, those of the first form (`temp` read as `temperature`, `repeat-penalty` as
  `repetition-penalty`, the later line of a key held twice). A key the file does not hold is absent.
- `forms`: `{"llama.cpp", "strata"}`, `null` where the profile has no form. Else `values` holds the
  section's other keys (no name key, no neutral key) and `available` says whether the engine can be used
  (true for llama.cpp, Strata installed for Strata). The llama.cpp form also carries `projectUrl`, the
  section's `; url = ` comment or `""` (`ini::project_url_of`), and `origin`, `{"repo", "tag", "commit"}`
  of its `model` in `model-origins.ini` (CM6; `tag` may be `""`): `null` with no row, and when the manager
  refuses the origin read.
- Every value is as the file's parser reads it (`ini::parse_sections`): trimmed, cut at the first `;` or
  `#` (`q8#0` reads as `q8`), a repeated key keeping its last line, no path resolution and no check, so a
  profile the manager would refuse at a save can still be shown.
- `tags`: the profile's list in `model-tags.ini` (MT2).
- `usedBy`: the instance profiles whose entries list it, both engines'.
- `shadows`: `[{"profile", "profileName", "id", "name", "enabled", "engine"}]`, one per Shadow of the model
  in each instance profile, `[]` when none (STEP 31: the page can say why a delete is refused).
- `revision`: the SHA-256, lowercase hex, unkeyed, of the record's section and each form's section, each
  preceded by its file's name (`Files::revision`). A section is taken from its header through its last
  non-blank line, without that line's ending (`section_body`), so it survives a bff restart and another
  profile's edit leaves it. The save sends it back ([below](#the-save)).

| Status | Body | When |
| --- | --- | --- |
| 200 | the document | the read answered |
| 401 | `session-required` | no session, the manager not connected to |
| 403 | `session-not-administrator` | the manager refused the read for that user; the session ends, as the list's |
| 404 | `no-model-profile-named` | no file holds that section, or the name is llama-server's global `*`. `args` is `[id]` for a name a model profile can carry, `[]` for one the id check refuses and for a run of dots |
| 503 | `client-unavailable` | no manager, one that went away during the read, or one that outlives the 5 s deadline |
| 502 | `client-other` | anything else, never the manager's detail |

A read runs no content check and writes nothing.

`DELETE /api/profiles/model/{id}/forms/{engine}` (`remove_form`) removes one form, keeping the record,
the tags, the other form and the files on disk, through `RemoveModelProfileFormAs` under the write's
15 s: 200 `{"running", "notConverged"}`; 404 `unknown-route` for an `{engine}` other than `llama.cpp` or
`strata`; 404 `no-model-profile-named` for a profile with no form on it; 409 `model-profile-assigned`
while an instance profile of that engine holds a Shadow of it; another refusal of the manager is 422;
401, 403, 503, 504 and 502 as the save's.

### The save

`PUT /api/profiles/model/{id}/document` (`model_document.rs` `save`) is the model profile page's save:
`{"revision", "values"?, "forms"?: {"llama.cpp"?, "strata"?}}` in, `{"revision", "running",
"notConverged"}` out. Each object holds only the keys that changed, a string the text to write and `null`
the key to remove: `values` the neutral keys, each form its engine's own. The manager edits each section
in place (02h D-a): the keys not listed, the comments and the rest of the file stand byte for byte.

The keys the llama.cpp form may touch are `checks::WEB_MODEL_PROFILE_KEYS` less the neutral ones: the
GPU distribution keys `device`, `split-mode` and `tensor-split` joined them at 66b2bb3 (the design's
G1), the page's control for them being the GPU distribution card, which IP5 (0d855368) took off the model
profile page (`fe/briefs/14-gpu-distribution.md`); `n-cpu-moe` at 4cfa909 (L3, an
integer 0 to 4096, `checks::MODEL_PROFILE_INT_KEYS`) and `override-tensor` at 6570557 (J1). The model's
source, `model`, `hf-repo` and `hf-file`, joined at b1e52c8 (M3b, [below](#the-source-a-save-carries)).
`mmproj` and `model-draft` joined at 8f0fb69e (38K), `hf-repo-draft` with them, and `mmproj-url`, `no-mmproj`
and `spec-type` at d00f28c7 (19c-K1). `ple` joined at brief 101 (a plain text field of the Assets card). Only `moe-cache-mib` and, since brief 94 (49f6f740), `moe-cache-cpu-share` are still refused
(`checks::MODEL_PROFILE_KEYS_NOT_ON_WEB`: both are entry keys, the cache edited on the entry page since brief 95); the repo assets are checked [below](#the-source-a-save-carries). The page sends no placement key (`checks::PLACEMENT_KEYS`) since IP5
(0d855368): it owns none of them ([above](#the-model-profile-page)), and a body that carried one is refused by
the manager on a tree its migration has written (`checks::model_profile_placement`, run at the write in
`crates/manager/src/manager/service.rs`), so the set above is wider than what a migrated model profile
takes; the page has the words for that refusal (`api-model-profile-placement-key`, IP5.7), which show only
for a key of a hand-edited file.

The Strata form takes `strata_cfg::MODEL_KEYS` less the name and the neutral keys.

The body is read in full before a file is opened, and is refused whole:

- 400 `model-profiles-malformed`, the manager not asked: not `application/json`, not JSON, no `revision`
  string, `values` or `forms` not an object, an unknown engine, a key outside its list, a value that is
  neither a string nor `null`. A neutral or Strata value holding a control character is refused too; a
  neutral value is trimmed of spaces and tabs and must not be empty.
- A llama.cpp form value empty, holding a control character beyond a tab, or starting or ending with a
  Unicode space beyond a space or a tab (the writer keeps that byte, the parser reads it away): the same
  400. Its values are trimmed of the spaces and tabs no reader keeps.
- A llama.cpp form value holding a `;` or a `#` (`checks::comment_markers`): 422 `comment-markers`, the
  keys in `args` sorted, the first of them as `field`.

Then one connect as the signed-in user reads the three files (the reads' 5 s): no file holding the
section, no form, or llama-server's global `[*]` is 404 `no-model-profile-named`; a revision that is not
the body's is 409 `model-profile-changed-elsewhere`; a form named that the profile lacks is 400. A
llama.cpp form then passes [the source checks](#the-source-a-save-carries).

Each form in the body is one `UpdateModelProfileAs`, llama.cpp first, each sending the whole neutral list
and the whole form, so a body of `values` alone is one call, on the first form. Each call carries the
manager's revision of that engine's view, and before each later call the files are read again: a change by
another writer to that form's section or to the record's neutral values stops the save with 409. There is
no retry on a 409. A later call that fails leaves the earlier ones written.

The 200 carries the document's new revision. `running` is the ids of the running instances left drifting,
so their launch no longer matches the files, and `notConverged` the instances left not yet fitted, each
`{"instance", "key", "args"}`, both the union of the calls' answers.

| Status | Body | When |
| --- | --- | --- |
| 200 | `{"revision", "running", "notConverged"}` | every call landed; also a limit that ran out after they all had, `running` and `notConverged` empty |
| 400 | `model-profiles-malformed` | above |
| 401 | `session-required` | no session, the manager not asked |
| 403 | `session-not-administrator` | the manager refused a read or a write for that user; the session ends |
| 404 | `no-model-profile-named` | above; `args` as the page read's |
| 409 | `model-profile-changed-elsewhere` | the revision is stale, the manager's revision of a call is (`Changed`), or another writer came between two calls |
| 413 | `payload-too-large` | a body over the bff's 64 KiB limit ([above](#saving-the-server-file)) |
| 422 | `{"key", "args", "field"}` | the bff's comment-marker or source check |
| 422 | `{"key", "args", "field"?, "part", "saved"}` | the manager's refusal of a call: `part` is `model` when `field` is a neutral key the body changed, else the engine of that call; `saved` the engines already written. Among them among them `model-profile-model-missing` (args the model profile, the instance and the file, `field` `model`: a file the new render puts in effect on an instance is not on the node), `model-profile-over-memory` (args the model profile, the instance, the MiB it needs and the MiB those GPUs have, no `field`: a model profile the write makes larger does not fit the usable memory of the GPUs the instance's server profile names, 5fb7b0e), `device-bad-name` (args the key and the entry, `field` the key: a `device`, `device-draft` or `mmproj-device` entry llama.cpp's parser throws on, judged on the value the preset reader sees, never against the node's probe) and `tensor-split-format` (args the whole value, `field` `tensor-split`: weights the engine's parser throws on); `override-no-pattern`, `override-no-device`, and on a changed line `override-tensor-space` (a space at the ends of a rule's pattern or device) and `override-bad-device` (a device not of letters, digits and `_`, or the CPU not spelled `CPU`), args the rule's position first, `field` `override-tensor`; `model-profile-device-outside` (args the model profile, the instance, the key and the device, 4cfa909: see [the device bound](#the-device-bound)), `model-profile-placement-key` (args and `field` the key: a key of `checks::PLACEMENT_KEYS` left in the section, the manager's check above), the manager's `model-profile-bad-projector-url` (args the URL) and `model-profile-projector-off` (args the value), and its `model-profile-download-key` (CM4, rule 6: args the key, `field` the key; a body that sets `hf-repo`, `hf-repo-draft`, `mmproj-url`, `hf-file` or another download key is refused there, the bff fetches and checks nothing for them: [the source a save carries](#the-source-a-save-carries)) |
| 503 | `client-unavailable` | no manager, with no write asked yet |
| 504 | `client-timeout` | a write was asked and its outcome is unknown, the rule the server save shares ([above](#saving-the-server-file)); the writes' 15 s are counted from the request |
| 502 | `client-other` | anything else, never the manager's detail |

A failure after a call has written carries `saved` whatever its status, so the page reads the document
again; on a 504 it is a lower bound, the call in flight being unknown.

### The source a save carries

Slice M3b (b1e52c8) of "Choosing the model file on the web" in `ARCHITECTURE.md`: the save checks the
model source of the section as the save leaves it, before the write is asked, so a refused source leaves
the file holding the source it had.

- **Exactly one of `model` and `hf-repo`, and `hf-file` only beside a repo**: else 422
  `model-profile-bad-source` `[id]`, `field` `model`.
- **A `model` the body changed** is a path the manager's walk of the engine's models folder names
  ([above](#the-node), asked inside this save): else 422 `model-profile-model-not-listed`
  `[path]`, `field` `model`.
- **A `mmproj` or a non-repo `model-draft` the body changed** is a path of the same walk: else 422
  `model-profile-model-not-listed` `[path]`, `field` the key. A `model-draft` beside an `hf-repo-draft`
  is no node path and is not walked.
- **A cleared `mmproj-url`** clears the `mmproj` beside it, unless the body sets one.
- **Every download key goes to the manager** (CM4, rule 6): `hf-repo`, `hf-repo-draft`, `mmproj-url`,
  `hf-file` and the rest of `checks::DOWNLOAD_KEYS` are neither parsed, listed nor fetched by the bff;
  the manager's `model-profile-download-key` refusal comes back as 422 with `field` the key. Gone from
  the save since CM4b: `hf-repo-invalid`, `model-profile-file-not-listed`,
  `model-profile-projector-not-in-repo`, the `model-profile-draft-*` refusals, the projector
  `model-profile-bad-source` rule and the derivation of `mmproj` from `mmproj-url`. `hf-repo-invalid`
  stays for [`GET /api/hf/files`](#the-hugging-face-file-listing).
- **A value the body leaves alone is never checked**, so a source the `pai` wrote outside the lists
  stays saveable.

### The device bound

The manager refuses a model profile that names a GPU outside the `Devices` of the server profile of an
instance the profile is effective on (4cfa909, L4; `pai-core` `checks::devices_outside`): the entries of
`device-draft` and `mmproj-device`, and the device of each `override-tensor` rule (since 6570557, J1),
a buffer type such as `CUDA_Host` judged as a device name like any other, so refused unless `Devices`
names it. Names compare case-insensitively; `CPU` and `none` name no GPU and pass; an unset `Devices`
refuses nothing and `Devices = none` refuses every GPU; a `[*]` value counts for the sections that
inherit it. It runs in the fit of the pair a re-rendering write renders: a model profile save, an
instance profile's entry save, a server profile switch and a server profile save that narrows
`Devices`, and only a pair newly outside is refused, so a profile already outside does not block an
unrelated write. The answer is 422 `model-profile-device-outside`, args the
model profile, the instance, the key and the device; through the model profile save its `field` is `args[2]`, the
key (`field_of` in `model_profiles.rs`), and the entry's save marks the same `field`, the key (`refused_of` in
`instance_pool.rs`), the fe naming it in the section's alert (`fe/src/InstanceProfilePage.tsx`) and, on the
entry page, on the GPUs fieldset (`fe/src/InstanceProfileModelEntry.tsx`, DV2 c7051ac3).

A model's own `device` is bounded apart (DV1 ce78ccec, DV1b 947149db): the render writes it as the
model's pin while `checks::devices_outside` leaves it inside `Devices`, else as `Devices` (an unset
`Devices` bounds nothing: [crates/README.md](../README.md#through-the-manager-linux-windows), the
Running bullet), so the check above does not judge it. The instance profile's entry save
(`PUT /api/profiles/instance/{id}/models/{model}`) does, before writing anything: a `device` the
entry does not already hold that names a GPU outside the `Devices` of that instance profile's server
profile is 422 `model-profile-device-outside`, args the model profile, the instance profile (its
name, else its id), the key and the device, and `field` the key, the third arg (`service.rs`
`check_entry_device_bound`; `instance_pool.rs` `refused_of`). A value the entry already holds is
never refused, so a pin saved outside before DV1 stays until it is changed; a body with no
`device`, and a server profile with no `Devices` or whose file cannot be read, judge nothing.

### The model info

`GET /api/profiles/model/{id}/model-info` (`model_profiles.rs` `model_info`, e1de6be slice L2, the
tensor list 6570557 slice J1; the design "Layers, MoE and tensor placement on the web model profile
page" in `ARCHITECTURE.md`) relays the manager's `ModelInfoAs` asked as the signed-in user on one
connect: the layer facts of the GGUF file the model profile names
([crates/README.md](../README.md#through-the-manager-linux-windows), the `ModelInfo` bullet, says how the manager finds and
reads it). The model profile page stopped reading it with IP5 (0d855368), whose save took the
placement cards away, and the instance profile's entry page reads it today (IP6c b6080ec3,
`fe/src/InstanceProfileModelEntry.tsx`, [below](#the-web-ui-fe)): the GPU and Tensor cards need the
block count and the tensor list for the Blocks mode (LS1, d6181ff, `fe/src/gpuBlocks.ts`). The 200 is
always one shape, each part `null` where the
manager answered none:

    {"model": "<the resolved path>",
     "info": {"blockCount", "moe", "expertCount", "expertUsed", "mtpHeads",
              "tensors": [{"name", "bytes"}], "tensorsTruncated",
              "architecture": <string> | null, "architectureKnown": <bool> | null} | null,
     "reason": {"key", "args"} | null}

`mtpHeads` is the file's `<arch>.nextn_predict_layers` as a number, 0 for none (M36a, the manager's `mtp_heads`). `architecture` is the GGUF's `general.architecture`, relayed trimmed (null when it is blank, longer than 64 bytes or holds a control character) and `architectureKnown` whether the installed llama.cpp lists it (null when unknown: no list file, an unreadable list, a Strata model profile, or no name); both keys are always there (LA3, LA4). `reason` is the why of a read that found no facts (`model-info-fetched`, `model-profile-no-model`,
`model-info-missing`, `model-info-unreadable`, and for a Strata model profile with a blank `native` `model-info-no-native`; a Strata profile's file is its absolute `native`, protocol 25, SG1 5afdc1ec). `tensors` is every tensor of every shard, each shard's
in data-offset order, shard after shard, `bytes` the span from its data offset to the next one's; the
manager cuts the list at the first row past 20 000 rows or 917 504 bytes of the rows' JSON
(`gguf_shape::MAX_TENSOR_ROWS`, `MAX_TENSOR_LIST_BYTES`, so the reply fits the pipe's 1 MiB frame) and
sets `tensorsTruncated`. The bff relays the list as it comes: it sorts, filters and caps nothing. The
read moves the session's idle deadline, as a user read does.

With `?engine=llama.cpp` or `?engine=strata` the facts are of that form's file (`ModelInfoOfAs`); any
other query is 400 `model-profiles-malformed`; without it the read is `ModelInfoAs`.

| Status | Body | When |
| --- | --- | --- |
| 200 | the document above | the manager answered |
| 401 | `session-required` | no session, the manager not asked |
| 403 | `session-not-administrator` | the manager refused that user; the session ends |
| 404 | `no-model-profile-named` | no section of that name in llama.cpp's two files or Strata's, or `*`; the session kept |
| 422 | `{"key", "args"}` | another keyed refusal of the manager; the session kept |
| 503 | `client-unavailable` | no manager, or one that outlives the 5 s read deadline |
| 502 | `client-other` | anything else, never the manager's detail |

### A model profile in both files

An id in both files is listed once, as on, with the copy `models.ini` holds. Under the manager that
state is a leftover of an earlier install: the manager's start merges the switched-off pool into
`models.ini` (its sections appended after the switched-on ones) and removes `models.ini.disabled`,
and a write of that name is refused, so nothing moves a section into it (IP7f, 1724495d). Where the
`pai` runs the engine itself, on macOS, the per-user pair stays and its switch keeps the rule:
an id in both reads as on, and switching off writes the disabled file first, whose check accepts the
section that is already there, mending the state. The global `*` is the one name that can never reach
that state through these routes: it is not a model profile, the list has no row for it in either file
and the page read and the save answer 404 for it, so only `pai model-profile disable`, which lists `[*]` as a model profile,
(`PLAN.md` 11b), can put it in the disabled file, from which the model-profile-id
check then refuses to move it back. Read from the code on 2026-11-17, not tested: `PLAN.md` 11b lists
the missing tests,
and the plain write that creates a new disabled file (racing a file that appeared in between) is its
other leftover.

### What has run

The bff's own tests only, at the time: `tests/model_profiles.rs`, `tests/model_profiles_switch.rs` (retired
with the switch, IP4f) and `tests/server.rs`, whose
fake manager answers a compare and swap only when the expected text is what it answered for that file
in that
test, and records every write, so the order of the two writes and the text of each are pinned.
Green 2026-11-17 at 594e15e, rerun the same day (23, 48 and 64 tests in the three suites,
`cargo test -p pai-bff --test model_profiles --test model_profiles_switch --test server`); after the
preset to model profile rename, `model_profiles.rs` (24 tests) and `model_profiles_switch.rs` (48)
were green again on 2026-11-18 at 8a2dc5b, with the read, the save and `--lib` (32, 47 and 44), and
`server.rs` was not rerun. The section read adds
`tests/model_profile_read.rs`, over the same fake manager: 32 tests, green 2026-11-17 on the tree at
36a892d, pinning the document's seven fields, the values as the parser holds them, a repeated key's last line, the
url comment, the global `*`, the `unknown-route` 404 below the path, and the revision stable across a
neighbour section and a final line break (`cargo test -p pai-bff --test model_profile_read`). The save adds
`tests/model_profile_save.rs`, over the same fake manager: 52 tests (3eb24b2, 26f5413, plus 16e6693's
over-memory 422 carrying no `field`, plus 66b2bb3's four: the GPU distribution keys landing in the
section, a refusal of one marking its control (`device-bad-name` the key it names, `tensor-split-format`
`tensor-split`), a device the probe does not know being saved, and a `;` in a device value staying the
bff's own comment-marker 422), and the body read on
its own in `src/tests/model_profile_body.rs`: 24 tests, pinning the body's shape and its refusals, the key
set, the comment-marker 422 and its `field`, the revision compare and the compare and swap's 409, the
edits in key order and the untouched commented line, and the 200 that writes nothing; both rerun green
2026-11-17 on the tree at c919ccd (`cargo test -p pai-bff --test model_profile_save --lib`), the save
suite at 48 and the whole bff (434) green again at 16e6693 (its report). The pool list's
`assignments`, and the `restart` of the switch and of the save, were pinned in those same suites
(the field, the switch and those tests went with IP4f, 3a378163): 28,
52 and 55 tests, beside the body module's 24, green with the whole bff (583 tests, the count of the
`#[test]` and `#[tokio::test]` attributes of the crate's 21 targets) at 2d9a4c8 (the suite's report,
not a rerun here): the list's four calls and the record's refusals, and which
instances a switch or a save names to restart, a record section naming a gone instance among them.
The listen
address and the `Host` guard are `tests/listen.rs` (17 tests) and `tests/origin.rs` (40), rerun
green 2026-11-19 on the tree at 42e5c23, the guard's re-read of the machine's names included
(`cargo test -p pai-bff --test listen --test origin`); the hand check of a
`0.0.0.0` listen above predates them. The `; url =`
reader moved with it, into `pai-core`, and its two tests went too
(`cargo test -p pai-core -- project_url`). In the list and the switch suites: the list
skipping `[*]` in both files
(`the_global_section_is_not_a_model_profile`), the switch's 404 for it with nothing written
(`switch_for_the_global_section_is_404_and_moves_nothing`), and the 200 for a move whose writes
landed when the read back, or the states, run out. A read back that fails after a landed move, and
the ids `**` and ` * `, have no test (`PLAN.md` 11b). The limits the service runs with, 5 s of read,
15 s of write and the device read's 35 s, are pinned by `the_write_limit_outlasts_the_read_limit`
(`src/tests/timeouts.rs`) and `the_devices_deadline_is_the_probe_bound_plus_five_seconds`
(`tests/node_devices.rs`). The list with its port, tags, server profile and boot flag, and the tags
write, are
`tests/instances.rs` (36 tests: 33 of them green 2026-11-20 inside the whole bff suite (455) at
ff406b8, the two of the boot flag at b5fdf9e, the one of `serverProfile`
(`the_row_carries_the_server_profile_the_manager_names`) with the whole bff (583) at 2d9a4c8); the
rule's refusals of a server profile's tags, and their `field`, are pinned in `src/server.rs`'s own
tests. The server file's name is the record's, for the read and the save, and the 404 that reads
nothing for an id the record does not name or a section naming no profile, are
`the_read_is_the_profile_the_record_names`, `the_save_is_the_profile_the_record_names`,
`a_row_naming_no_profile_is_no_instance` and
`an_id_the_record_does_not_name_is_no_instance_and_asks_no_file` (`tests/server.rs`), green
2026-11-20 at b5fdf9e. The node read is `tests/node.rs` (15 tests), green 2026-11-20 at b5fdf9e inside the whole bff
(467): the document, an empty host name answered as `localhost`, the version files read at each request
(an empty file a null version, a non-file, a file over the cap, a line that is not printable ASCII and a
package of no engine all left out, the backends sorted), `engines: []` with no folder, and 401 with no
session, the manager never asked. The device list read is `tests/node_devices.rs` (12 tests,
66b2bb3), reported green with the whole bff (596) at a1a3458 (its report, not a rerun here): the 401
that connects to nothing, the connect naming the signed-in user and the one `DevicesAs` call, the
document's rows in the probe's order with the probe's moment beside them and the host's `ramMib` and
`cpuThreads` as the manager answered them, a CPU-only node and a node no probe answered answering an
empty list with 200 (the two numbers answered all the same), the 403 that ends the session, the 503
of a manager that outlives the 35 s bound, and the 502 that carries no detail. The pool's five routes
are `tests/server_profiles.rs` (27 tests),
reported green with the whole bff (504) at b535304 (its report, not a rerun here). The `[Server]
Devices` key (R2, 3aaa4dc) is pinned in both suites, the instance's and the pool's: the read carrying
the file's list as one string and `null` when the file names no key, a save of the list landing
verbatim (`none` included), a save of `null` writing no key, a save of another key keeping it, the 422
`device-bad-name` naming `Devices` with nothing written, and the same key's `;`/`#` as 422
`comment-markers` naming `Devices`. Green with the whole bff (605) at 3aaa4dc (its report): on that
tree `tests/server.rs` holds 83 and `tests/server_profiles.rs` 30 test attributes (a count of the
attributes, not a run). The Hugging Face listing is `tests/hf_files.rs` (18 tests) and the node's model
files are `tests/node_model_files.rs` (10), both green 2026-11-25 on the tree at 1ef9ca8
(`cargo test -p pai-bff --test hf_files --test node_model_files`): the runner's argv (`-q` first, no
`location`, the bff's own config), every spec through `parse_spec` so a refused id fetches nothing, the
401 that fetches nothing, HF's 401/403/404 as the one `hf-repo-unavailable`, a 3xx as `hf-repo-moved`
with no second request, the third concurrent caller as 429 and a listing that failed giving its slot
back, the 10 min window (a tagged call leaving the bare repository's cache alone), and the document with
a `value` carrying `hf-file` only for a tag that names several candidates; beside them the model-files
rows relayed as the manager answered them, asked as the signed-in user, with the 401 that asks nothing,
the 403 that ends the session, the 503 of no manager and of an answer past the bound, and the 502 with no
detail. The source keys of a save (M3b) are pinned in `tests/model_profile_save.rs` (68 test attributes
on this tree, a count, not a run). Since NB8c the `model_profile_read`, `model_profile_save`,
`model_profile_origin` and `model_profile_tags` suites drive the document routes; the counts and runs
above are of the earlier ones. **Nothing here has been called against
a real manager**: no signed-in route has (the real install of 2.99.1 on Ubuntu 26.04 answered
`/api/version` and `/api/instances` (that read of 2026-11-14 predates the `Instances` call, which no
real manager has answered), [above](#running-it)), and on Windows the code is type-checked
for the GNU target, never run.

## The Hugging Face file listing

`GET /api/hf/files?repo=<id>` (`crates/bff/src/hf.rs`, 04e085d, slice M2 of "Choosing the model file on
the web" in [ARCHITECTURE.md](../../ARCHITECTURE.md)) answers the GGUF files of one Hugging Face
repository, grouped as the files to pick: one row per quantization, its shards counted, its size, its
`sha256` and the `mmproj` and drafter beside it, each carrying the `value` a model profile save sends as its source.
The listing itself is `pai-core`'s (52b2460, M1: `pai_core::hf` is the two GETs, the refs one for the
commit and the recursive tree one for that commit, and the mirror of llama.cpp's file rules that groups
the rows into candidates, moved out of `pai-app`, which keeps the search, the download and the fit). Like
the device list it is gated by a session and `Sessions::current` moves that session's idle deadline.

- **The browser sends a repository id, never a URL or a host.** `pai_core::hf::parse_spec` (which holds
  it to `valid_repo_id`) judges it before anything is fetched, and the two URLs are built from the fixed
  endpoint `pai_core::hf::bff_endpoint`, `https://huggingface.co/`: `MODEL_ENDPOINT` and `HF_ENDPOINT`
  reach nothing here.
- **The runner is the bff's own** (`curl_argv`, `curl_config`), not the app's: `-q` first (no
  `~/.curlrc` of the service's account), `-sS`, the config on stdin (`-K -`) and **no `-L` anywhere**, so
  a 3xx stops here and no request reaches a host the answer names. The config is
  `pai_core::hf::bff_curl_config`, with the account's token when there is one (below): `proto =https` (curl restricts a redirect's protocol,
  never its host), `connect-timeout` 10 s, `max-time` 20 s, `max-filesize` 16 MiB.
- **The token**: the listing sends the node's account access token while it is fresh (`now` before
  `ExpiresAt`), read when the listing starts. A 401 or 403 with it is asked once more without it, so with
  no account a gated, a private and a missing repository answer the same. The read waits 2 s
  (`HF_TOKEN_TIMEOUT`); a manager that does not answer in time gives no token.
- **The cache is per repository**: a 10 min window (`CACHE_WINDOW`), 64 repositories (`CACHE_REPOS`), and
  at most 2 listings running at once (`MAX_CALLS`), the third caller answered 429. The save's check of a
  `hf-file` reads through this same cache ([below](#the-source-a-save-carries)), warm when the picker
  listed the repository just before the save.
- **The whole read has 25 s** (`HF_TIMEOUT`, `lib.rs`), the curl bounds inside it.

| Status | Body | When |
| --- | --- | --- |
| 200 | `{"source": "hf", "repo", "revision", "projectors": [{"file", "size", "sha256", "url"}], "drafters": [{"file", "kind", "specType", "shards", "size", "sha256"}], "files": [{"tag", "file", "shards", "size", "sha256", "sidecars": {"mmproj", "drafter"}, "value": {"hf-repo", "hf-file"}, "default"}]}` | the listing answered: `revision` is the commit the tree was read at, `projectors` every unsplit `.gguf` whose name holds `mmproj`, by path, with its `resolve/main` URL (K2, 6fdb1405), `drafters` the MTP, DSpark, DFlash and Eagle3 files by name, one entry per split with its shards, `kind` and `specType` `draft-<kind>`, each file in exactly one of the two lists and the `files` rows being the rest, `sidecars.mmproj` a path or `null`, `sidecars.drafter` `{kind, file}` or `null`: the drafter llama.cpp's `find_best_sibling` would pair at the row's tag (MTP > DSpark > DFlash > Eagle3), `null` when none or the pick is no `drafters` entry (a separate small model stays an ordinary row the user may pick as a draft), `value` the source keys a save sends (`hf-file` in it only when the tag names several candidates, or nothing), `default` marking the row the picker opens on |
| 401 | `session-required` | no session, nothing fetched |
| 400 | `hf-repo-invalid` `[repo]` | no `repo`, or one `parse_spec` refuses; nothing fetched |
| 404 | `hf-repo-unavailable` `[repo]` | Hugging Face answered 401, 403 or 404: with no token a gated, a private and a missing repository answer the same |
| 429 | `hf-busy` | two listings are already running |
| 502 | `hf-repo-moved` `[repo]` | a 3xx: the runner follows no redirect |
| 502 | `hf-bad-answer` | an answer that names no model to pick: not JSON, over the cap, no branch, a repository with no GGUF |
| 503 | `hf-tool-missing` | this machine has no `curl` |
| 504 | `hf-unreachable` | Hugging Face was never reached: no host, no connect, no answer in time |

**The New model profile form's Hugging Face source reads it** (`fe/src/ModelSource.tsx`).

## The Hugging Face account

The node has one Hugging Face account (ARCHITECTURE.md "(9) M5", accepted 2026-12-03; built and installed on this Linux node 2026-12-03). The bff runs the device flow and the refresh; the manager stores the tokens
([crates/README.md](../README.md#through-the-manager-linux-windows)). Behind a session, like the other
routes; the writes under the `Origin` and `Host` guard. Two paths, four methods:

- **`GET /api/hf/account`** answers 200 `{configured, connected, account, scopes, expiresAt, state, flow}`.
  `state` is `none`, `ok`, `refresh-failed` (Hugging Face refused the last refresh; the access token is
  used until `expiresAt`) or `expired`. `flow` is null, `{"state": "other"}` for another session's flow, or
  the owner's: `state` `pending`, `denied`, `expired` or `failed`, with `key`, `userCode`,
  `verificationUri` and `expiresIn`. Never a token or a device code. It moves no idle deadline.
- **`POST /api/hf/account`** (empty body) starts the device flow and answers 202 with the owner's flow. A
  press while the owner's flow is pending answers that flow. 409 `hf-client-id-missing` or
  `hf-client-id-invalid` (nothing sent), 409 `hf-flow-running`, 502 `hf-bad-answer` or
  `hf-client-rejected`, 503 `hf-tool-missing`, 504 `hf-unreachable`.
- **`DELETE /api/hf/account/flow`** cancels the owner's flow: 204. 409 `hf-flow-running` while it is
  being written, or for another session's.
- **`DELETE /api/hf/account`** (disconnect) clears the record as the signed-in user, then revokes the
  refresh token best-effort: 200 `{"revoked": bool}`. The local clear stands either way. A disconnect also
  ends a flow of any owner (`hf-flow-ended`). A manager refusal answers as the other writes do
  (`session-not-administrator` ends the session).

**The client id.** `[Hf] ClientId` in `bff.ini` overrides `pai_core::hf_account::DEFAULT_CLIENT_ID`, which
is `None` until the project registers its OAuth app. Blank or absent is unset; a value outside
`[A-Za-z0-9-]{1,64}` is refused. It is read at each start of a flow, so no restart. A client id is public.

**The flow.** One per bff process, in memory; a bff restart drops it. The device request asks
`gated-repos` only. The poll waits the interval (5 s at least) before each request, adds 5 s on
`slow_down`, and doubles its wait after a transport failure, 429 or 5xx, up to 300 s, never below the
interval. It stops at the deadline (`expires_in`, at most 900 s) or when a cancel, a sign-out or a
disconnect ends the flow. On success the scopes may only be `gated-repos`, `openid` or `profile`, else the
tokens are revoked and the flow is `hf-scope-too-wide`; the name comes from `whoami-v2` (blank when that
fails); then the pair is written for the signed-in user. A user who has left `pai` is refused and the pair
revoked.

**The refresh.** One task, at start and every 5 min: it refreshes when less than the smaller of 24 h and
half the token's lifetime is left. `invalid_grant` sets `refresh-failed` and no further try is made with
that refresh token; any other failure waits for the next tick.

**Not verified.** No test runs against the real Hugging Face: each uses a fake poster or fetch. The access
token's lifetime from the device flow is not documented; the answer's `expires_in` decides, to be measured
at the first real connect. The engine takes the token since patch 0007
(M5f, 80775c91 on main): llama.cpp's own check refused an OAuth token before it, so a node token alone did
not fetch a gated `hf-repo`. Checked on 2026-12-03 with the installed llama-server against a local stub
endpoint, never against the real Hugging Face (`patches\llama.cpp\README.md`, 0007).

The node's page reads the account and disconnects it (E1); the connect page starts the device flow (E2), and a refused repo shows its two links (E3); both installed
2026-12-03.
Source: `crates/bff/src/hf_account.rs` (the flow, the refresh, the routes), `crates/core/src/hf_account.rs`,
`crates/bff/tests/hf_account.rs`.

## Downloads

`POST /api/downloads`, `GET /api/downloads` and `DELETE /api/downloads/{job}` (`crates/bff/src/downloads.rs`,
1e1ef047, CM6, brief 48 section 4) start a Hugging Face download on the node, list the node's jobs, and cancel
or discard them. Each acts as the signed-in user through the manager's `StartDownloadAs`, `DownloadsAs`,
`CancelDownloadAs` and `DiscardDownloadAs`. The session rules and the failures that are not a keyed refusal
are the create's ([above](#the-create-and-the-delete)): 401 `session-required`, 403 `session-not-administrator`
ending the session, 503 `client-unavailable`, 504 `client-timeout`, 502 `client-other`.

**The start** takes `{"repo", "file", "sidecars", "name"}` and nothing else. `repo`, `file` and `name` are text
without control characters; `sidecars` is a list, possibly empty, of `mmproj`, `MTP`, `DFlash` and `DSpark`
(case-insensitive) with at most one speculator. Any other body is 400 `downloads-malformed`, a body too large
413 `payload-too-large`, the manager not asked. The answer is 202 `{"job"}`. The manager's refusals keep their
keys: 409 `model-profile-name-taken` `[name]` and 422 `invalid-model-profile-id` `[name]`, both with
`field: "name"`; 409 `download-busy`; 422 `download-name-unwritable` `[text]` (the repo or file name),
422 `download-placed-path-refused` `[text]` (a sidecar) and 422 `not-on-this-os` (Windows). The write runs under its 15 s.

**The list** answers `{"jobs"}` in start order, each job `{"job", "state", "name", "repo", "done", "total",
"profile", "error"}`. `state` is `running`, `done`, `failed` or `cancelled`; `done` and `total` are the job's
bytes (`total` 0 until the size is known); `profile` is the id of the model profile a done job created, else
`null`. `error` is `null` unless the job failed: a refusal the manager encoded is decoded to its key and args,
any other text becomes `download-failed` with the text as its one arg. The list is a poll: it reads the session
as a gate and leaves its idle deadline where it was ([above](#the-session)), under the read's 5 s. On Windows the
manager answers `not-on-this-os` and the list is 200 `{"jobs": []}`, so it reads the same on every OS.

**The cancel and the discard**: `DELETE /api/downloads/{job}` with no query cancels the job and keeps its
partial; `?discard=1` drops the partials. Both answer 204 with no body. Any other query is 400
`downloads-malformed`, the manager not asked. Errors: 404 `download-unknown` `[job]` for a job the manager does
not hold; 409 `download-running` for a discard of a running job; 422 `not-on-this-os` on Windows. The write
runs under its 15 s.

Tests: `crates/bff/tests/downloads.rs`. Each row also carries `engine` (`llama.cpp` or `strata`), and `phase` and `shadow`
(S8d5), null for a llama.cpp row and for a Strata row until the job reports them. `source` (S8d8a) is the
llama.cpp model profile a Strata prepare started from, null for a llama.cpp row. `shadowName` (SD107) is the
name the Shadow took (its `display-name`), null when the job added none and for a llama.cpp row.

## Strata prepare

`GET /api/strata/scan?profile=<id>` and `POST /api/strata/prepare` (`crates/bff/src/strata_prepare.rs`, S8d5,
ARCHITECTURE.md "Strata as the second engine" (7)) scan a llama.cpp model profile's GGUF files for Strata and start
the prepare of one build as a download job. Both act as the signed-in user through the manager's `StrataScanAs` and
`StartStrataPrepareAs`, and the failures are the downloads' ([above](#downloads)).

**The scan** answers the manager's `ScanAnswer` with its field names, the multi-word ones in camelCase (`canStart`,
`optionalMissing`). With no session it is 401 `session-required`, checked before the query is read; a missing or
malformed `profile` is then 400 `model-profiles-malformed`, the manager not asked.

**The prepare** takes `{"profile", "build", "mtp", "vision"}` and, optionally, `"instanceProfile"`; any other
key (a `name` included, NB8c) or shape is 400 `downloads-malformed`, the manager not asked. The answer is 202 `{"job"}`, the job's row read
through the list with `engine` `strata`. A job already running is 409 `download-busy`. The manager's refusals of the
prepare keep their keys: 409 `model-profile-name-taken` `[name]` with `field` `name` (a node not migrated, where the
job makes a new Strata profile; on a migrated one it adds the Strata form to `profile`); 422 `strata-build-unknown`;
422 `strata-instance-profile-unknown`; 409 `strata-form-exists` `[name]` for a profile that already has a Strata
form, and a neutral value Strata refuses 422 under Strata's key with `field` the key (NB7).

## The instance profile pool

`GET`/`POST /api/profiles/instance`, `GET`/`DELETE /api/profiles/instance/{id}`,
`PUT /api/profiles/instance/{id}/server`, `POST /api/profiles/instance/{id}/models` and
`GET`/`PUT`/`DELETE /api/profiles/instance/{id}/models/{model}` (`crates/bff/src/instance_pool.rs`,
IP4c, built 2026-11-28, e69b8f98, on the manager's verbs of IP4a (d044867d) and IP4b (4db952c7);
`ARCHITECTURE.md` IP4, copied by [`fe/briefs/api-contract.md`](../../fe/briefs/api-contract.md)):
the pool's list, one profile's page, one model entry of it read, saved and removed, the create (of the
defaults, or a copy of a profile the pool holds), the add (an empty entry, or one holding exactly a
source entry's settings), the removal and the server switch. All nine are
behind sign-in and every one of them asks `private-ai-manager` on **one connect
as the signed-in user**, so the gate is the model profile pool's: 401 `session-required` with no
session (the manager not connected to), 403 `session-not-administrator` and the end of the session
when the manager refuses that user, the reads included, a read being a verb of the same guard. The
pages are the pool's list, one profile's page and one entry of it, served since IP6 (IP6a c1a0500d,
IP6b 2083c50c, IP6c b6080ec3: [below](#the-web-ui-fe)); the fe's stub
(`fe/src/test/bff.ts`) answers all nine.

What they read and write is the manager's record `instance-profiles.ini` in the engine's config
directory (`paths::instance_profiles_ini`, beside `instances.ini`): one `[<p>]` section per profile,
naming the server profile it binds, and one `[<p>/<s>]` entry per Shadow (STEP 31) of a model profile
the profile serves: `same-as` the model profile's id (changed by the entry's save, step 44), `display-name` the name it is served under (renamed by the entry's save, STEP 34), and
the hardware keys. The entry's `<s>` is its id on the routes (`{model}`), and `{model}` also takes the
Shadow's name or, when the model has one Shadow in the profile, the model's id.
A Shadow's section may carry `enabled = false` (35a, 2794c33e), written by `PUT .../models/{m}/enabled` (35c): the render leaves that Shadow out of the instance's `models@<id>.ini`, and the entry and its name stay in the pool, so the profile's `shadowCount` and the model profile's `shadows` still count it, the latter with `enabled: false`. llama-server stops offering it at the instance's next start.
The manager is the only writer, and every value here is one of its verbs (`InstanceProfiles`, `GetInstanceProfile`, `CreateInstanceProfile`, `CopyInstanceProfile`,
`CopyInstanceProfileCarrying`, `CreateInstanceProfileNamedCarrying`,
`DeleteInstanceProfile`, `AddInstanceProfileShadow` (STEP 31; it replaces `AddInstanceProfileModel` and
`AddInstanceProfileModelFrom`),
`RemoveInstanceProfileModel`, `SetInstanceProfileModel`, `SetInstanceProfileServer`, and `SetInstanceProfileShadowEnabled` (35b, c88f5d3f), each with its
`As` form): the bff opens no file, the entry key counts and the revision being read out of the pool
text `GetInstanceProfile` answers, parsed with `pai_core::instance_profiles::parse`. The reads are on the reads' 5 s, the writes on the write's 15 s
`WRITE_TIMEOUT` ([above](#saving-the-server-file)), a write answering 503 `client-unavailable` while
its call was never handed over the manager and 504 `client-timeout` once it was, its outcome unknown,
as on the server profile pool.

- **`usedBy`**, on the list's rows and on the page, is computed by the bff from the instance rows'
  `instanceProfile` (`used_by`): no verb answers it, and `Instances()` is asked of any caller, so the
  record read rides the same connect as the pool's read. A profile no instance runs answers no rows.
- **The revision** rides the wire for the entry's save alone: a SHA-256 hex, lowercase, of the profile's id
  and THAT entry's own bytes (the model and its keys in the file's order: `entry_revision`, 19d B2,
  16c0230d), so a sibling entry's save, an added entry, a server switch and an edit of another profile leave
  it alone. The profile page's `revision` stays the hash of the profile's whole own sections (the `[<p>]` and
  its `[<p>/*]`), and no write compares it. The save reads the pool text on the connect of the write, looks the profile
  and its entry up in it (a missing one is the read's own 404, no write asked), compares the hash it
  was sent (a stale one is 409 `stale-revision`, no write asked), hands the manager that same text so
  the manager's own compare closes the window between the read and the write, and on its `Changed` reads
  the pool once more, within the write's limit, and writes again when the entry is unchanged on the fresh
  text (a changed or a second `Changed` is 409 `stale-revision`, a removed entry or profile the read's 404,
  a failed re-read or a limit before the second write 503, a limit after a write was asked 504), and answers the hash of
  the text the write LEFT, read back off the manager, so the page can save again without reading
  again. A set-like change carries no revision: the switch of the server profile and the removal of an
  entry are refused by the manager on their own.
- **The entry save's `values`** is the entry whole, an object of the keys the entry is to hold: a
  string is the value to write, and `null` reads as the key the entry is not to hold, so its pair is
  dropped from what the manager is handed (`values_of`) and the key goes from the entry, an empty
  entry included (the model profile save's rule, `model_profiles.rs` `parse_body`). A value that is
  neither a string nor `null` is 422 `model-profiles-malformed`, the manager not asked. The manager
  refuses `moe-cache-cpu-share` (brief 94, 49f6f740; `checks::cpu_share`): `not-a-number` for a text
  that is not a finite number written with a point (a decimal comma, a blank text, NaN, inf: llama.cpp
  reads it with `std::stof`, which stops at a comma), `share-out-of-range` for a number outside 0 to 1;
  both 422 with `args` the key and the value, `field` the key (`refused_of`, `KEY_IS_FIELD`). A `null`
  removes the key. The page turns a typed decimal comma into a point and sends a blank as the key removed (brief 94.6).
  The entry save also refuses a positive `moe-cache-mib` under `split-mode = tensor`, judged on the values it sends
  (brief 95.9; `checks::moe_cache_split`): 422 `moe-cache-with-tensor-split` with no args, `field` `moe-cache-mib`
  (`refused_of`). A positive `moe-cache-mib` below the experts of one token of the model
  (`pai_core::moe_cache::check_floor`, read from the model file's header) is 422
  `moe-cache-below-floor` with `args` the sent value and the floor in MiB, `field` `moe-cache-mib`; it is
  judged only when a key the floor depends on changes, and a header that cannot be read passes.
- **The affected answer** is what every write that re-renders answers, read off the manager's
  `Affected`: `{"running": [<instance id>], "notConverged": [{"instance", "key", "args"}]}`, the
  running instances the write left drifting from the pair they launched with, and the instances it
  leaves not yet fitted, each with the manager's key and args. The instances a server switch does not
  fit are rows of `notConverged`, not a refusal. The create answers 201 `{"id"}` (a new profile runs
  nowhere, so it renders nowhere) and the profile's removal 204; the entry's add answers 201 with the
  affected answer.
- **The add's source pair** (S17c, dd6f498f): `fromProfile` and `fromModel`, each optional, both
  present is a copy through the manager's `AddInstanceProfileShadow`, the new Shadow holding exactly
  the source entry `[<fromProfile>/<fromModel>]`'s hardware keys, the manager's checks run
  on them before a byte; both absent is the plain add; one present or a source that is not text is
  400 `instance-profile-malformed`, the manager not asked. The copy's source refusals mark the `from`
  field, the add form's source control: a source profile the pool has no section for is 422
  `no-instance-profile-named`, a source entry the profile does not list 422
  `no-instance-profile-model` (the entry's own 404 is not what the copy's source answers); the
  missing target keeps the plain add's 404 `no-instance-profile-named`, the manager answering
  `NoInstanceProfile` for the target too, its check running before the source's, so the echoed name
  tells the two apart (equal to the path's id is the target). Every other failure is the pool's write
  failure, the check keys keeping their own status and `field` (`copy_entry_failure`).
- **The keys** are the manager's own, except the ones the contract renames, mapped by `write_failure`
  and `refused_of`: a name the id rule refuses is 422 `invalid-instance-profile-id` with `field: "id"`,
  a name the pool has 409 `instance-profile-name-taken` with `field: "id"`, a server profile that is
  not on the node 422 `no-server-profile-named` with `field: "server"`, a model profile that is not
  there 422 `no-model-profile-named` with `field: "model"`, a profile an instance runs 409
  `instance-profile-in-use` naming that instance. A refusal carries `{"key", "args"}` and, when it is
  of a value of the body, `field`, never the manager's detail.
- **`crates/bff/tests/instance_profile_routes.rs` is 108 tests** (attributes counted) over the nine routes on the same fake
  manager as the other suites: the shape of each answer, including the create from `from` (the copy of
  a source, the 422 naming the source, the 422 of a body naming both sources), the add as a copy (the
  201, the two source refusals at 422 with `field: "from"`, the missing target's 404, a check key's
  own status and field, the two 400s), `usedBy` computed from the record, the revision of the
  entry's save and its 409 and retry, the 404 answered before the record is asked, the 422 with
  a `field` and the 409 without one, the 503 of a write never handed over and the 504 of one that was.
  **Nothing here has been called against a real manager.**

## The association routes

**Retired**: IP4f (3a378163) removed the four routes that wrote the record `assignments.ini`,
`PUT /api/instances/{id}/profiles/server`, `GET|PUT /api/instances/{id}/profiles/model` and
`PUT /api/instances/{id}/profiles/model/{profile}`, with the manager's verbs and the record: the
router answers them 404. The instance profile pool is their place: the server profile an instance runs
is the `ServerProfile` of the instance profile its record names
([below](#the-instances-profile-and-address)), the model profiles it serves are that profile's entries
([above](#the-instance-profile-pool)), and the address it listens on sits in the record beside the
profile. The manager's start folds an install's `assignments.ini` into the pool and the record, backs
it up as `assignments.ini.2.99.0` and removes the file, and a write of that name is refused as a name
it does not serve (IP7f, 1724495d).

## Creating and removing an instance

The two writes that make an instance and take its record away, each on one connect as the signed-in
user, under the write's 15 s ([above](#the-instances-from-the-manager)). The manager is the only
writer of the records, and it is the one that does the work: a create appends the section of
`instances.ini` (naming the instance profile and the port it was given, IP4b, 4db952c7), writes the
render `models@<id>.ini` off the pool, and drops the leftovers of a
same-named instance removed before the manager existed; a removal takes the instance's unit, the whole
pair it renders (`models@<id>.ini` beside `launch@<id>.ini`) with the record of the pair its launch
left, its default state folder `state/<id>` (snapshots, a Strata instance's learnt expert profile, logs; a profile's own
`StateDir` elsewhere is never touched), and its record section, the record last, the pool and the server profile
it named staying (IP3c: the pair is one state). (`CreateInstance` / `RemoveInstance`, their checks
and their order: [crates/README.md](../README.md#through-the-manager-linux-windows).)

| Route | Answers |
| --- | --- |
| `POST /api/instances` | `{"engine", "instanceProfile"}` in, two strings, and `label` (text) optional. An `id` in the body must be a string if present and is never checked or sent. 201 `{"id", "port"}` with the id the manager drew and the port the manager picked from the range, the instance's address with no second read, and the instance inactive: it has no model profile and its start at boot is off. 400 `instance-malformed` with no args, when the body is not JSON, not an object, missing one of the three keys, one of them not text, **or the body names `serverProfile` at all**: that is the key of the create this one replaced, and a body carrying it is refused, never read as the instance profile that supersedes it. The manager is not connected to. A body over 64 KiB is the extractor's 413 `payload-too-large`, after the session check ([above](#saving-the-server-file)). 422 `unknown-engine` `[engine]` with `field` `engine`, 422 `no-instance-profile-named` `[name]` naming the bind the body asks for, the manager refusing a name `instance-profiles.ini` has no section for, 404 `client-no-server-profile` `[name]` and 409 `client-server-profile-in-use` `[profile, instance]` naming the server profile the instance profile names, one step behind, 409 `address-in-use` `[the other instance]` when that address is the address of another instance, 422 `invalid-hostname` `[host]` when its host is a name this machine cannot look up, 503 `no-free-port` `[first, last]` naming the two ends of the range when the node holds a port at every one of them, 409 `instance-exists` `[id]` for an id the record already has a section for, 422 `engine-ports-invalid` `[value]` when `manager.ini` `[Node] EnginePorts` is no range. Any other check the manager ran keeps its own key and values, as a 422 with no `field`. 503 `client-unavailable` with no manager, or a 15 s that ran out before the call was handed over; 504 `client-timeout` after it (below). 502 `client-service-failed` with no args when the service manager refused, 502 `client-other` with no args for anything else the manager failed as. |
| `DELETE /api/instances/{id}` | 204 with no body. 409 `instance-running` `[display name]` for an instance that is up, 409 `instance-rekeying` `[display name]` while the manager moves it (M8), 404 `client-no-instance` with no args for an id the record does not name and for an id that is not a name at all (the manager's `InvalidId`), 503 `client-unavailable` and 504 `client-timeout` as for the create, and the two 502s as above. A removal is refused while the instance runs, so the caller stops it first; the fe does not ask, its Remove is offered for a stopped one. |

- **The checks are the manager's and the bff keeps the key.** `instance-bad-id`, `instance-exists`,
  `instance-rekeying`, `instance-running` and `unknown-engine` are keys of
  `crates/core/strings/cli.toml`, and the manager's refusal names in `args` the value it refused. The one
  refusal of the create form's values that carries a `field` is `unknown-engine`, which marks `engine`; the bff sends
  no `id`, so `instance-bad-id` reaches no route. The rest answer with none: a server profile that is not there, a
  profile a running instance holds, an address in use, a host that does not resolve and an id already
  in the record are not about a value of the form.
- **Both write as the signed-in user, and a refusal of the user ends the session**, exactly as the
  server save ([above](#saving-the-server-file)): the session is the proof, the principal rides the
  call, and the same 403 `session-not-administrator` is answered for an account the manager no longer
  accepts, ending the session.
- **A write handed over the manager and not answered is 504 `client-timeout`, the outcome unknown**:
  the 15 s ran out after the hand-over, or the manager was lost after it, and the bff cannot know
  whether the manager wrote. The session lives on. Before the hand-over (no manager, a connect that
  did not return in time) it is 503 `client-unavailable` and nothing was written (since 57666cb). A retried create of an instance
  the first one did write is 409 `instance-exists`, which is how the ambiguity shows, and the read of
  the list is the truth.
- **The reply's id is the id the body sent**, read before the manager is asked, and its `port` is the
  one the manager picked, carried out of the task so a limit that runs out once the create landed
  answers the address it gave, as the pool's entry save carries its revision out.
- **The create is on the write's 15 s, not the reads' 5 s**: the create checks the address of the
  instance profile it binds, whose refusals name a host that does not resolve, an address another
  instance holds, and a port range with nothing free in it ([below](#the-instances-profile-and-address)).
- **`crates/bff/tests/instances.rs` is 54 tests** over these two routes and the `removable` of the
  list: the shape of the replies, the exact `args` of each key, the 422 with a `field` and the 409
  without one, the 504 of a manager lost after the write was handed over, and the 403 that ends the session.
  A refusal test asserts the `args` and, where the key has one, the `field`: that is all the fe has to
  show. **Nothing here has been called against a real manager.**

## The instance's profile and address

`PUT /api/instances/{id}/profile` and `PUT /api/instances/{id}/address` (`crates/bff/src/instances.rs`,
IP4d, built 2026-11-28, 870fa961, on the manager's `SetInstanceProfile` and `SetInstanceAddress`, and
`SetInstanceBind` for the bind choice since BL5, deceded8 and 91c315f1): the
instance profile the record binds, and the address of the record's section. Both are behind sign-in,
both act for the signed-in user on one connect (`configure`, so a refusal of that user is 403
`session-not-administrator` and ends the session), both are on the write's 15 s, and both answer the
affected answer `{"running", "notConverged"}` ([the instance profile pool](#the-instance-profile-pool)):
the instances this write leaves running, and the ones it leaves not yet fitted, each with the manager's
key and args. Neither carries a revision of its own on the wire: the bff reads the text the manager
compares and hands it over with the write, so the manager's own compare covers the window the read
leaves. The id of the path is answered from the record of the instances first, the ids read on the same
connect compared without case: an id the record does not name is 404 `client-no-instance` with nothing
written, no write asked.

| Route | Answers |
| --- | --- |
| `PUT /api/instances/{id}/profile` | `{"instanceProfile": "<name>"}` in, one string, a body nothing can be made of being 400 `profile-malformed` with the manager not connected to. The revision is the pool's text of the profile named, read with the one verb that answers one profile (`instance_profile`, as on the pool's routes): a pool with no such section is 422 `no-instance-profile-named`, with no write asked. 200 with the affected answer. The manager judges the address the instance would launch with (IA1, dc2c1936: the new profile's server profile with the record's `Hostname` and `Port` over it, the instance itself left out) as the address write judges one: 409 `address-in-use` `[the other instance]` when it is another instance's, 422 `invalid-hostname` `[host]` for a host that does not resolve (the shared mapping, untested on this route), 409 `bff-port-in-use` `[]` or `gateway-port-in-use` `[]` when the manager names the web service or the gateway as the holder (`pai_core::bff_cfg::SERVICE_NAME`, `gateway_cfg::SERVICE_NAME`; any address, the port alone), 409 `stale-revision` with no args when the pool moved between the read and the write, 502 `client-other` for the manager's `Io`. |
| `PUT /api/instances/{id}/address` | `{"hostname", "port"}` in: the port a string, and a `null` hostname the empty host, the key the manager takes away. Or the bind choice `{"bind", "port", "dynamicPort"}` (BL5): `bind` a string, `dynamicPort` a boolean (absent is `false`), `port` a number, absent or `null` only with `dynamicPort` true (the manager draws it); handed to `SetInstanceBind`, which writes `Bind`, `Port` and `DynamicPort` and removes `Hostname`, while the `hostname` body removes `Bind` and `DynamicPort`. A body naming both `bind` and `hostname` is 400 `address-malformed`, the manager not connected to. A body that is not an object, a missing key, a port that is not a string, and a hostname that is neither a string nor `null`, are 400 `address-malformed`. The revision is the `instances.ini` text read here, a file the manager has not written read as the empty text. 200 with the affected answer. 422 `invalid-port` `[key, value, min, max]` (the manager's `not-whole-number-in-range` renamed, as on the pool's routes), 422 `invalid-hostname` `[host]`, 409 `address-in-use` `[the other instance]`, 409 `bff-port-in-use` `[]` and 409 `gateway-port-in-use` `[]` (the web service or the gateway holds the port), 409 `stale-revision`, 502 `client-other`. The bind choice adds 422 `{key, args, field: "bind"}` for `bind-invalid`, `bind-loopback-interface`, `bind-interface-unknown` `[name]` and `bind-no-address`, and 503 `no-free-port` `[first, last]` when the range holds no free port; its 200 adds `bind` and `port`, read back from the instance's row after the write so a drawn port shows at once (best-effort: a failed read answers the affected answer alone, the write having landed). |

- **Neither carries a `field`**, the bind choice's `bind-*` refusals apart (`field` `bind`): an address
  in use, a port out of the range and a host that does not resolve are the manager's rules about the
  instance, not about a value of a form the page sent, and the two writes have no create form.
- **The time limit is the pool's**: 503 `client-unavailable` while the call was never handed over the
  manager and nothing was written, 504 `client-timeout` once it was, the outcome unknown, the session
  living on ([above](#saving-the-server-file)).
- **`crates/bff/tests/ip4_instance_routes.rs` is 22 tests** over the create, the removal, the profile
  switch and the address write, and the five new keys of the list, on the same fake manager: 201 with
  the id and the picked port, a body naming the retired `serverProfile` refused as 400, the 404
  answered before any write, the affected answer of both writes, the `null` host clearing the host, the
  `field`-less 422s and 409s, the 503 of a write never handed over and the 504 of one that was, and the
  403 that ends the session. **Nothing here has been called against a real manager.**

## The web UI (`fe/`)

React + Vite in TypeScript, exact versions in `fe/package.json` and a committed
`package-lock.json`, styled with plain CSS (`fe/src/index.css`). Its design guide is `fe/DESIGN.md`,
kept by the `designer`; the slice briefs and the API contract the fe is built against
(`api-contract.md`) are in `fe/briefs/`.

**A shell with hash routes** (`fe/src/App.tsx`, `fe/src/route.ts`), since the bff serves only `/`
and `/assets/`: a skip link, a banner (Sign in, or the user and Sign out, no role word: fe slice R4,
1827023), a nav (behind a Menu button below 960px; fe slice N1, `fe/briefs/20-nodes-menu.md`: **Overview** first;
then a **Nodes** group, `nav-nodes`, holding the host as a link to `#/node`, `nav-host` (named by the host;
`This node` while the name is unknown; brief 34), with the computer icon, and under it its instances as links named by `instanceName` (f70d631, 16 17f.2: the label, the
engine and the port, the id alone), the box icon; then a
**Profiles** group, `nav-profiles`, holding **Server profiles**, `nav-server-profiles`, the server icon
(098c177), and **Model profiles**, `nav-model-profiles`, the layers icon, each one the current item for
its own page (`aria-current` "page") and for a profile's page ("true", 16 17a.2); and last, in a list of
its own, **About**, the info icon, `nav-about`) and the route's page, whose heading takes the focus and names the document title on a
change. Each page reads
its data once when it opens and never shows a reply's text. The shell reads `GET /api/version` once per
session (`readVersionInfo` in `fe/src/version.ts`, since fe slice AN5): the host name it answers names the nav's instance group and the
Overview's section, the plain words standing when the read has nothing to say, and a failure signs
nobody out; a sign-out and a sign-in read it again. An old `#/models` bookmark is rewritten to
`#/profiles/model` (`legacyHref`, 05b.8 and 05b.9), the rest of the address copied byte for byte.

| Route | Page | Who |
| --- | --- | --- |
| `#/` | The Overview: the version (`/api/version`, a fixed message on any failure) and the instances (`/api/instances`) as a table of instance, each a link to its page, and state (the five known states as Running, Stopped, Starting, Stopping, Failed; another as `Unknown (<name>)`), with an engine column only when they run on more than one engine; a message when there is none. The section is named by the host the shell read. Each tile carries its facts with the list, no read of its own: the port, the tags, and a Start at boot row from `boot`, absent when that is `null` (fe slice 12 T1, boot from 13 N.1). A tile whose `converged` is `false` also says `Latest settings not applied` (`unfit-tile`, NC, ac9a1c09; the reason is on the instance page). Each tile ends with the instance page's run buttons (Start, Stop, Restart, the ones its state cannot use disabled, the names carrying the instance, the run logic shared with the instance page in `fe/src/run.ts`, A1 ffa71ac): one write at a time per tile, the outcome in a status or alert line under them with a link to the instance page, an accepted write whose state has not settled saying it was sent, a 504 reading the list again at once, and a 409 `instance-no-model-profiles` saying the instance has no model profile to serve. Both reads are 401 with no session, so an unsigned visitor has nothing to show (user, 2026-11-19; the sign-in-only shell the web UI shows here is `fe/briefs/09-signin-only.md`, slices S1a and S1b) | signed in; otherwise the sign-in form in its place |
| `#/sign-in` | The sign-in form (`POST /api/session`) | anyone |
| `#/instances/<id>` | The instance's id, engine and state (from `/api/instances`, kept live), Start, Stop and Restart (`POST /api/instances/<id>/start`, `/stop`, `/restart`; a 409 `instance-no-model-profiles` says the instance has no model profile to serve, A1 ffa71ac), Start at boot (`GET` and `PUT /api/instances/<id>/boot`, both behind the session), the tags field (`PUT /api/instances/<id>/tags`, 12 T1), and a pencil after the heading, named for editing the display name, whose Save sends `PUT /api/instances/<id>/label` (f70d631, 16 17f.5 to 17f.9, 17f2 4c53fb5: the field opens with the label, a text that trims to the label the instance has sends nothing, an empty one clears it and the focus goes back to the pencil, a 504 says the write is not confirmed; 17f's **Rename** is gone). The Server section names the server profile the record gives the instance, as a link to that profile's page: the Server form is on the profile's page, not here (17a.10, 098c177). Under it, the **Instance profile** section names the instance profile the record gives the instance, as a link, with a select of every other profile of the pool and a button that writes the choice through `PUT /api/instances/<id>/profile` (26.13, IP6f de3f9d3f), and the **Address** section is the host and the port of the record, each checked before it sends and written by `PUT /api/instances/<id>/address` (26.14); each answers the affected answer and says a restart is needed when `running` names the instance. Where a gateway is installed, the **On request** section (`fe/src/OnRequest.tsx`, brief 127) holds **Start on request**, written at once, and **Takes turns with**, saved by its own button, each with its own About (the section's title has none). While this instance's Start on request is off, a box not already saved cannot be ticked and a saved one can be removed: a rule of the page only, `PUT .../turns` and `pai instance group` accept such a set. 17d's Server profile switch and 17e's Model profiles section are gone with them, the instance profile carrying both | signed in; otherwise the sign-in form in its place |
| `#/profiles/model` | The model profiles of every engine (`GET /api/profiles/model`) as a table of four columns, Model profile, Engines (marked "(not available)" for an engine that is not), Used by and Actions (`fe/src/ModelProfiles.tsx`), the rows in the list's order, filterable and sortable. Each name's cell shows the row's `tags` as muted text, and the filter finds them (31 B.3, MT3). No on/off switch since IP5 (0d855368): the switch route is retired ([above](#the-switch)). The Used by cell reads the row's `usedBy`, the instance profiles listing the model, answered by the list since IP8 (c828957d), and `No instance profile` (`model-profiles-unused`) when it is empty. Each row ends with a 40 px minus named `Delete model profile <id>` (`fe/src/RowDelete.tsx`, 22D4 eb042d8): inert (`aria-disabled`, drawn inactive) with the reason `An instance profile uses it: remove it from that instance profile to delete this one.` while `usedBy` names one, the one rule of `fe/src/modelProfileDelete.ts` the page shares (IP5.3, IP5.6); pressing it opens a confirm as a row of the table right after the row (for a profile on both engines it says both forms go, `model-profiles-delete-question-both`), whose **Delete** sends `DELETE /api/profiles/model/<id>`; the row leaves the list when it lands, every row's minus going inactive with the write, and a refusal reads the list again and puts its words on the line above the table (409 `model-profile-assigned` naming the profile and the instance profiles, 404 `no-model-profile-named` saying it is gone, a 504 `Not confirmed:` read again to see whether it went), the focus landing on the next row's minus ([above](#the-create-and-the-delete)). At the end of the list a `+` named **New model profile** (`fe/src/NewModelProfile.tsx`, 22C1, 22C2) discloses the create form: the Name, and the **Start from** picker of three choices, a model file on this node read from `GET /api/node/model-files`, a Hugging Face repo's file read from `GET /api/hf/files`, or a copy of a profile the pool holds (CP3 67b52e46), sent as `POST /api/profiles/model` with `{id, values}` or `{id, from}` ([above](#the-create-and-the-delete)) | signed in; otherwise the sign-in form in its place |
| `#/profiles/model/<id>` | One model profile, read from `GET /api/profiles/model/<id>/document`, reached from the row's id link in that table (`fe/src/ModelProfilePage.tsx`): the way back to the list and the profile's name as the heading. One page for every engine (brief 121): a part **Every engine** with the Tags card (its list saved at once through `PUT /api/profiles/model/<id>/tags`, outside the Save bar; 31 A.2) and the **Sampling and reasoning** card of the neutral values, then one part per engine form, llama.cpp and Strata (`fe/src/StrataModelForm.tsx`: Model files, Speculation). The part headings, and an **Engines** row of one chip per form, are drawn only when the node lists two engines or the profile has a Strata form. **Add to Strata**, in that row, is offered on a two-engine node for a profile with a llama.cpp form and no Strata one, and opens the [Strata prepare](#strata-prepare); **Remove from <engine>**, in a part's heading row, only with both forms, sends `DELETE /api/profiles/model/<id>/forms/<engine>` after a confirm, and is inactive while an instance profile holds a configuration of it on that engine or the page has unsaved edits. Then the head's Used by row (IP5.4: `No instance profile` muted, or one link per instance profile) with, under it, the note (`model-profile-placement-elsewhere`, 85.4, ee838812) that context, GPUs, layers, batch and cache are set for the model in each instance profile that lists it, one link per profile to its entry of this model, the links landing on that entry page ([below](#the-instance-profile-pool), IP6, `fe/briefs/26-instance-profiles.md`); with no profile listing it, `model-profile-placement-none` says so and links the Instance profiles page (`#/profiles/instance`). Its card titled **Cache reuse** (`model-profile-cache-reuse-card`, 85.5, ee838812) is the `kv-cache` card; the entry page keeps "KV cache". The llama.cpp part's cards are the model's own keys, IP5.5: the rows whose key is in `checks::MODEL_PROFILE_STAY_KEYS`, mirrored by `STAY_KEYS` in `fe/src/ModelProfileCards.tsx` (the model source, the `mmproj` and `model-draft` picks, the sampling, chat and reasoning, embeddings, `cache-reuse`, the image tokens, the speculation bounds), so every placement key of `checks::PLACEMENT_KEYS` is off the page, among them the GPU list `device`, `split-mode`, `tensor-split` and its rule rows, `n-gpu-layers`, `n-cpu-moe`, `moe-cache-mib`, the context and the batches, the cache types, the draft and vision devices, the memory fit, `load-on-startup`. The model's facts line is gone with them: the page asks [the model info](#the-model-info) only for the unknown-architecture notice and the MTP draft offer, not `GET /api/node/devices`, and there is no on/off switch (22 D4.9, A2 b3b1446 and `fe/src/modelProfileSwitch.ts` are gone). The card fields, the rule rows (`fe/src/TensorPlacement.tsx`) and the Blocks mode (`fe/src/gpuBlocks.ts`) stay in the code, filtered out by `STAY_KEYS` here, and drawn by the instance profile's entry page (IP6c b6080ec3, [below](#the-instance-profile-pool)). A save sends `PUT /api/profiles/model/<id>/document` with the page's revision and the keys that changed (2h.2, 9ea579d) and never a placement key (IP5.7); on a 409 the page reads again, makes the fresh revision and values its base and keeps the user's edits on top, to be reviewed and saved again (19d-F1, brief 41). The Save bar is the settings section's last child, sticky to the viewport's bottom edge (22 L2.B1, the user's ruling of 2026-11-26, reversing 22 D2.5 and D2.6), its group ordered Discard, Save changes, Delete (22 D4.30, L2.A2): **Delete model profile** (`model-profile-delete`) last of them, switched off with the reason of `fe/src/modelProfileDelete.ts` while `usedBy` names one (IP5.6); pressing it opens the confirm under them, whose **Delete** sends `DELETE /api/profiles/model/<id>`, and the page becomes the paragraph that says it is gone (e1eea89, 28a028f, 22D4 eb042d8, `fe/briefs/22-model-sources.md` 22 D.1 to 22 D.7 and 22 D4.9 to 22 D4.14); a refusal whose read again took the Delete away leaves its words in a paragraph of the bar's own | signed in; otherwise the sign-in form in its place |
| `#/profiles/server` | The server profile pool (`fe/src/ServerProfiles.tsx`, 17a, 17b): the pool read once each time the page opens from `GET /api/profiles/server`, one row per profile in the reply's order, the id a link to its page, the tags, and the instance profiles that name it each a link to its page (IP6f, de3f9d3f, 26.16: the port is the instance's, so the list lost its port column), the rows not sorted. At the end of the list a 40 px `+` (e73d922, 17b2.1) discloses the **Create** form in place: its one field is the name (26.16), sent as `POST /api/profiles/server` as `{engine, id}`, and the **Start from** fieldset (CP3 67b52e46) sends `{engine, id, from}` to copy a profile of the pool; a 201 opens the new profile's page, and a 503 or 504 reading the list again to say whether the profile landed (17b.4, 17b.5). Each row ends with a 40 px minus named `Delete server profile <id>` (`fe/src/RowDelete.tsx`, 22D4 eb042d8): it is switched off (`aria-disabled`, drawn inactive) while an instance profile names the profile, and its reason `An instance profile uses it: give that instance profile another server profile to delete this one.` shows as a line under the minus on hover and on focus; pressing it opens a confirm as a row of the table right after the row, whose **Delete** sends `DELETE /api/profiles/server/<id>`; the row leaves the list when it lands, every row's minus going inactive with the write, and a refusal reads the list again and puts its words on the line above the table (409 `client-server-profile-in-use` naming the instance, 404 `client-no-server-profile` saying it is gone, a 504 `Not confirmed:` read again to see whether it went) | signed in; otherwise the sign-in form in its place |
| `#/profiles/server/<id>` | One server profile's page (`fe/src/ServerProfilePage.tsx`, 17a.5 to 17a.9, 17b.6 to 17b.9): the way back, the id as the heading, and the whole Server form of that profile, read from `GET /api/profiles/server/<id>` (the server document plus `instance`) and saved as `PUT` there. Under the heading a definition row says **Used by**: `No instance profile` as muted text, or the instance profiles that name the profile, each a link to its page (22 D2.10, 26.16). The Save bar at the end of the form starts its group with **Delete server profile** (22 D4.10): switched off while an instance profile names the profile, its reason `An instance profile uses it: give that instance profile another server profile to delete this one.` a visible line under the bar's buttons; pressing it opens the confirm under them, whose **Delete** sends `DELETE /api/profiles/server/<id>` (22 D2.8, 22D4 eb042d8); a 409 `client-server-profile-in-use` read again leaves the words in a paragraph of the bar's own | signed in; otherwise the sign-in form in its place |
| `#/profiles/instance` | The instance profile pool (`fe/src/InstanceProfiles.tsx`, IP6a c1a0500d, 26.2): the pool read once each time the page opens from `GET /api/profiles/instance`, one row per profile in the reply's order, the id a link to its page, its server profile a link to that page, the model count, and the instances that run it, the columns not sorting (below 480 px the Server profile column folds into the name cell as a muted second line). The list's `+` at the end of the list discloses the create form (26.4): the name, a select of the node's server profiles read with the list, and the **Start from** fieldset (CP3 67b52e46), sent as `POST /api/profiles/instance` with `{id, server}` or `{id, from}`. With the copy radio checked and a source chosen, the source's entries show below the fieldset as a checked list with the in-use mark (no hide flag: S22 f13f10be removed the one 82 section 8 added, `fe/briefs/83-hide-flag-gone.md`), and the copy posts `carry` once any candidate is unchecked (82 section 8, S20b-5, `fe/briefs/82-add-form-listed-models.md`). Each row ends with the shared trash can (26.3): switched off with its reason while `usedBy` names an instance, its **Delete** sending `DELETE /api/profiles/instance/<id>` | signed in; otherwise the sign-in form in its place |
| `#/profiles/instance/<id>` | One instance profile (`fe/src/InstanceProfilePage.tsx`, IP6b 2083c50c, 26.5 to 26.8 and 26.12): the way back to the list, the id as the heading, the row of the instances that run it, the **Server profile** section naming the profile it runs as a link with a switch to every other profile of the pool (`PUT /api/profiles/instance/<id>/server`, no revision), and the **Models** section (85a, ee838812: `instance-profile-models-title`, the first column **Model**) listing the entries in the file's order with their Placement cell (86b, 239246b8: the context, then the device ids as written, then a count of the other keys, e.g. `ctx 4096 · CUDA0, ROCm0 · 1 more`, from the row's `values` (86a); with no context and no device, the count in words; with no key, llama.cpp's defaults; below 480 px the same text sits under the model name in muted type and the Placement column is hidden, each part kept whole: brief 87, step 30, 87a), each id a link to its entry page; an **Enabled** column holds a Serve switch per row (35d-A, 145f120d: `fe/src/entryEnabled.ts`, the one client of `PUT .../models/{m}/enabled`), a disabled row muted; each row has an **Add another Shadow** button (copy icon, named `Add another Shadow of <name>`; brief 88, `fe/src/ShadowAnother.tsx`) that opens its name form in place under the row, the name prefilled by `suggestShadowName` (`fe/src/shadowNames.ts`: the model profile's served name, then `<name>_cp01`, `<name>_cp02`...), and **Add Shadow**, which sends `POST /api/profiles/instance/{p}/models` `{model, name, fromProfile, fromModel}` with the row's entry as the hardware source. No model profile is made, so a change to the original reaches the Shadow; a refused name (409 `profile-name-taken`, 422 `invalid-model-profile-id`) marks the field and sends nothing else. The Duplicate of brief 85 and its copy notice are retired; a copy made before stays an independent model profile. Below 480 px the model names break anywhere in the column (85.12, CSS only). The add of a model profile (`POST .../models`, `{model, name}`, its select offering every named model profile of the pool, the ones the profile lists already included, since a model may be added again as a further Shadow, 88.2; the manager's 409 `instance-profile-model-listed` is retired) and the remove of one (`DELETE .../models/<model>`, the row's minus). A write that answers `running` names the instances leaves the restart offer under it (26.12); `notConverged` names why an instance is not fitted | signed in; otherwise the sign-in form in its place |
| `#/profiles/instance/<id>/models/<model>` | One model's placement entry of one instance profile (`fe/src/InstanceProfileModelEntry.tsx`, IP6c b6080ec3, 26.9 to 26.12): its head says that the page sets the context, GPUs, layers, batch and cache of this model in this instance profile only, and that its file, sampling, chat template and speculation are in the model profile, the two named and linked (`instance-profile-entry-split`, 85.3, ee838812), with a hint pointing to **Add another Shadow** in the list of this profile to serve the model again with other hardware settings (`instance-profile-entry-duplicate-hint`, the key kept from brief 85; the duplicate notice of 85.11 is retired). Read from `GET /api/profiles/instance/<id>/models/<model>`, its first card the **Common** card (86d, 239246b8: context, parallel, batch, ubatch, the cache types, GPU layers, then the GPUs, moved out of the cards that held them; brief 87, step 30, 87c: the GPU layers come first), and its K and V cache type hints (87e, brief 87, step 30) say how much memory q8_0 and q4_0 take against f16 (about half and about a quarter), then the model profile page's cards narrowed to the placement keys that moved there (`fe/src/EntryCards.tsx`; the MoE cache, `moe-cache-mib` (brief 95: a whole MiB field, blank or 0 off, with `model-profile-moe-cache-tensor-note` under it while the draft's split mode is `tensor`), is editable; the MoE cache share, `moe-cache-cpu-share` (brief 94, 49f6f740), is the row after it: an editable fraction from 0 to 1, never disabled, with the note `model-profile-moe-cache-share-off` while the MoE cache is off), the GPUs fieldset's hint the server profile's devices sentence once that name is known (86.22b), the GPU card's intro linking to Common (87c, focusing its first GPU checkbox) and its one-line split summary (`Now: CUDA0 60%, ROCm0 40%`, from the draft's devices, split mode and weights, no line with no GPU checked), the GPU and Tensor cards reading `GET /api/node/devices` and the model's facts `GET /api/profiles/model/<model>/model-info?engine=<the entry's engine>`, the model profile behind the entry (for a Shadow, its original) lending the `mmproj`, draft and other keys of its form of that engine, read from `GET /api/profiles/model/<model>/document`, to the rules that follow them, and the server profile the instance profile names bounding the GPUs fieldset (DV2, c7051ac3: its `Devices` read as the set, the CPU for `none` in any case, every GPU when unset, unknown when the read fails; the probe's rows narrow to the set only when there is one, a default line says what the model uses while no GPU is checked, and a checked GPU outside the set is marked on its row with one note above the rows, the 422 `model-profile-device-outside` landing on the fieldset: [the device bound](#the-device-bound)). The save sends `PUT` there with the read's `revision` and the keys that changed, a stale one being 409 `stale-revision`, after which the page reads again and keeps the user's edits as the model profile page does (19d-F1, brief 41); there is no Delete, the entry is removed on the profile's page; under the split paragraph, the button **Copy settings from another entry** (`instance-profile-entry-copy-open`, 86e, be8cdcd8) is drawn only when the profile lists another entry, and opens a panel in place (a card, 87d, its select wider): a select of those other entries (`instance-profile-entry-copy-from`) and **Replace settings**, which reads the chosen entry's `values` and fills the form with them whole, clearing the keys it lacks; nothing is written until Save changes, and Discard undoes it | signed in; otherwise the sign-in form in its place |
| `#/node` | The node's page, titled with the host's name (brief 34, reached from the node's name in the nav; `fe/src/NodePage.tsx`, fe slice AN5, `fe/briefs/18-about-node-info.md`), read again at every arrival from `GET /api/node` (an engine upgrade does not restart the web service): the host name, the operating system and kernel, the framework's version, one section per installed engine with its version and a row per GPU runtime package (the three known suffixes by their own word, any other as sent; a `null` version as Unknown, an engine with no runtime as None, CPU only, `engines: []` as a paragraph that there is no engine), then one block per GPU (vendor, PCI address, driver, Vulkan driver), with the live tiles ([above](#the-logs-and-the-nodes-metrics)); the page has no usage history of its own. When the reply carries `nodeInfo` (the manager did not answer), the OS and kernel show as Unknown and the GPU section is a paragraph saying the manager did not answer or could not read them. A **Copy this page** button copies the page's facts as plain text. A read with nothing to show is a fixed message, and a 401 ends the session | signed in; otherwise the sign-in form in its place |
| `#/about` | The framework's version and the operating system with its version (`fe/src/About.tsx`, fe slice AN5), read again at every arrival from `GET /api/version`; a **Copy this page** button copies its facts as plain text. A read with nothing to show is a fixed message, and a 401 ends the session | signed in; otherwise the sign-in form in its place |
| `#/settings/gateway` | The gateway on or off, its client base URL with a Copy button (brief 60, c1a39f97; since 66a, 0c7b198e, `<url>v1` from the `gateway.listen` row's `urls`: a page opened on loopback takes the first, another machine the first non-loopback one; the page-host rule on the effective address (`http://<host>:<port>/v1`) stays while the row has no `bind` or it is `all`), and the API keys card (list and delete, brief 61 GK2a ea57f78a; create, GK2b) (no link to the live traffic, which the Overview alone opens); where no gateway is installed a not-installed view instead, and where the manager cannot read `gateway.ini` a notice naming the file in place of the address and limits (brief 124, 41c082f2), and while the node has no key a warning (the gateway enabled on a network address, with Create a key) or a note (loopback, or not yet switched on) from `open` (brief 68 NK4, babc4c9a): `fe/src/SettingsGateway.tsx`, `fe/src/GatewayKeys.tsx` | signed in; otherwise the sign-in form in its place |
| `#/traffic` | The gateway's live traffic, in a window of its own without header or menu ([below](#the-live-traffic-window)) | signed in; otherwise the sign-in form in its place |
| `#/speeds`, `#/speeds/<config>` | The configurations with a speed history, and one configuration's charts, in a window of their own ([below](#the-speed-history-windows)) | signed in; otherwise the sign-in form in its place |
| `#/metrics/<metric>` | One metric's history in a window of its own, opened by a tile of the node page ([above](#the-logs-and-the-nodes-metrics)); an address that names no metric says so | signed in; otherwise the sign-in form in its place |
| anything else | Not found | anyone |

### The live traffic window

`#/traffic` (`fe/src/GatewayRoutes.tsx`, `GatewayTree.tsx`; briefs
`fe/briefs/132-gateway-live-traffic.md` and `134-traffic-window.md`) is opened by **Show live
traffic** on the Overview alone, shown where a gateway is installed. It holds the tree; the speed
charts are on [the node and instance pages](#the-speed-charts).

- **The tree**: Clients, the Gateway with its path, one branch per endpoint and a row per model and
  instance, from `/api/gateway/routes` (every 5 s while the window is visible and Live updates is
  on) and the traffic stream. A wave runs along the lines that carry traffic, in and out apart. The
  **Animation** switch stops the motion; it starts off when the system asks for less motion and is
  not remembered.
- **Figures**: a row under way shows the tokens read, of how many, and written, and the speeds, each
  only when the engine gives it; with no current speed it shows the last answer's, labelled.
- **Folding**: each branch folds, and **Collapse all** / **Expand all** does them all. A folded
  branch sums up its rows' states, faults first, with their traffic. The browser remembers the folds
  (`localStorage['pai-cards:traffic']`).
- **Session**: with Live updates on, the open window, hidden too, reads `/api/logs/gateway` on
  arrival and every 5 minutes, which renews the session as a followed log's window does
  (`tests/lt7_session_keep.rs`). When the session has ended the tree stays, with a Sign in button.
- With the gateway off the window says so and links to Settings > Gateway.

- **The session** (`fe/src/session.ts`) is read once at start from `GET /api/session`: only a 200
  `{"user"}` signs the page in (the reply carries nothing else: 296165f; a reply that still names a
  role field signs in the same way, the field ignored: 1827023), any other reply or failure leaves it
  signed out.
  Sign out is `DELETE /api/session`, signed out whatever it answers; a 401 from the server read
  signs the page out too, and a 403 from it ends the session at the bff, so the page's next call
  answers 401 ([above](#the-server-file-of-an-instance)).
- **A save** sends the file's revision and the typed values. Before it the form runs the client
  checks and marks the failing fields; the reply is read by its key: a refusal under the field it
  names, a stale revision (`server-changed-elsewhere`) with a Reload button, a 401 with a sign-in
  dialog that keeps the edits for the same administrator. Leaving the page with unsaved edits asks
  first: a link or Sign out in a dialog (`fe/src/Dialog.tsx`), closing or reloading the tab in the
  browser's own prompt; Back, Forward and a typed address do not ask yet.
- **Every model profile call of the contract is served**: the page's read, its save and its delete
  ([above](#the-save), [above](#the-create-and-the-delete)), the model info read
  ([above](#the-model-info)), and the Model profiles page's list and its create form
  ([above](#the-model-profile-routes)). The fe has no on/off switch since IP5 (0d855368), and the
  model info is read by the instance profile's entry page, not by the model profile's (IP6c). The
  list's **New model profile** form picks the model file from `GET /api/node/model-files` and a
  Hugging Face file from `GET /api/hf/files` (22C1, 22C2), and starts from a profile the pool holds
  (22C2, 5d7c6dd9). The fe is tested against that contract with mocked
  replies only, never against a real bff, so what those pages show takes a run on a machine. Everything the
  instance page makes is served: the
  server read and its save ([above](#the-server-file-of-an-instance)), the instance profile switch and
  the address write ([below](#the-instances-profile-and-address)), the run verbs and
  the boot read and write ([above](#running-it)); the bff serves `/api/session` and the manager
  checks the sign-in, so the pages behind it open: on a shipped install an instance page's server
  read is answered for a signed-in `pai` member, the manager having checked them at that call
  ([above](#the-server-file-of-an-instance)), and by the code its save, its run controls and its
  boot switch are answered the same way for that member; no sign-in has been run against a real
  manager.
- **Errors are `{"key", "args"}`** (`apiError` in `fe/src/api.ts`, the bff's shape since
  `GET /api/instances` moved to it); the message is picked by the key, never by the status, apart
  from 401. For the instances: `client-unavailable` (the manager is not running or does not
  answer), `client-not-authorized` (it refused the web service), anything else, a malformed reply
  or no answer included, as "could not be read". The server read adds `client-no-instance` (with a
  link back to the Overview); the sign-in tells `session-bad-credentials`,
  `session-not-administrator` (the password right, the account not in `pai`) and
  `session-too-many-attempts` (its seconds from `args`) from a generic failure.
- **Text goes in `fe/src/strings/en_US.json`**, linked by key through `t(key, ...args)`
  (`fe/src/strings.ts`), with `pai-core`'s rules: `{N}` placeholders filled by position, a missing
  key shown as itself.
- **Tests**: Vitest and Testing Library in jsdom, `npm --prefix fe test` from the repo root
  (`npm --prefix fe ci` first when `fe/node_modules` is missing).
- **Checks**, none of which writes a file: `npm --prefix fe run typecheck` (`tsc` over the app,
  `vite.config.ts` and, through `fe/tsconfig.test.json`, the tests, which `npm run build` does not
  type-check), `npm --prefix fe run lint` (ESLint, `fe/eslint.config.js`, no warning allowed) and
  `npm --prefix fe run format:check` (Prettier, `fe/.prettierrc.json`; `fe/.prettierignore` leaves
  out `fe/dist` and the designer's Markdown, `DESIGN.md` and `briefs/`). TypeScript stays on 6.0:
  typescript-eslint does not load 7 yet ("Later, not planned yet" in [PLAN.md](../../PLAN.md)).
- **Built by `xtask build`**, embedded in the binary by `crates/bff/build.rs`: which directory it
  embeds and when it notices a new `fe/dist` are in
  ["The web UI and pai-bff"](../../docs/build-compiling.md#the-web-ui-and-pai-bff).

### The speed charts

`fe/src/Speeds.tsx` (brief `fe/briefs/138-speeds-placement.md`): the **Speeds** section, a row for
each configuration with its prefill and generation over the last five minutes, no work drawn as a
gap, and links to its [history](#the-speed-history-windows). The node page has it above System; each
instance page shows the instance's own rows (`instance=`), with its own Live updates switch. Read
from `/api/gateway/speeds?range=5m&poll=1` every 5 s while the page is visible and Live updates is
on; it needs no gateway. It says by name which instances' speeds are not recorded (`unread`) and
which are not counted yet.

### The speed history windows

`fe/src/SpeedHistory.tsx` over the frame it shares with the metric windows (`LiveWindow.tsx`; brief
`fe/briefs/136-speed-charts.md`), opened from the Speeds section's **Speed history** and row links.

- **`#/speeds`** lists every configuration with a history, the last to answer first.
- **`#/speeds/<config>`** shows prefill, generation and conversation length on one time axis, over
  1 h, 4 h, 24 h, 7 d, 30 d or 1 y, with each speed's average and its figures as a table, and a
  choice of instance when there are several. Changes of settings or engine version are numbered on
  the plots; below them a table gives each change's **Before** and **After** (prefill, generation,
  length, answers; brief `fe/briefs/137-before-and-after-a-change.md`), or a plain list when no
  change carries them.
- **Reads**: the timed ones carry `poll=1` (every 60 s to every hour, by range, while the window is
  visible and Live updates is on); only opening the window and the user's choices move the idle
  deadline, so an open history window does not keep the session.

## Tests

`cargo test -p pai-bff` needs no node: without `fe/dist` it embeds the fixture
`crates/bff/fe-fixture/`. `tests/fe.rs` checks that the routes serve, byte for byte, the directory
the build embedded (`PAI_BFF_FE_DIR`); `tests/instances.rs` drives `/api/instances` and its tags
write (`PUT /api/instances/{id}/tags`) against a fake
manager (`router_with`, a short timeout); `tests/session.rs` drives `/api/session` through
`router_with_session` with a fake authenticator and a clock the test moves;
`tests/authenticator.rs` drives `SystemAuthenticator` over a fake manager client, the same `Connect`
the bff's other routes use (never PAM, `LogonUserW`, the bus or the pipe), and pins how the
manager's two answers become `Identity` or `AuthError`; `tests/server.rs` drives
`GET` and `PUT /api/instances/{id}/server` the same way, over a fake manager;
`tests/ip4_instance_routes.rs` drives the create, the removal, the profile switch and the address write
of one instance, and the five new keys of the list, over the same fake (IP4d, 870fa961);
`tests/instance_profile_routes.rs` drives the nine routes of the instance profile pool
([above](#the-instance-profile-pool)) over the same fake, whose `Instances` rows make `usedBy` and
whose own compare answers a stale revision (IP4c, e69b8f98); `tests/model_profiles.rs`,
`tests/model_profile_read.rs`, `tests/model_profile_save.rs` and `tests/model_profile_create.rs` drive the model
profile list, the document, its save, the create and the delete, and `tests/nb7_one_model_profile.rs` the
document of a migrated node and the retired routes' 405, over fake managers; in the first four the
compare and swap lands only when the `expected` text is what the fake answered for that file in that
test (a missing file answers `Changed`, as the real manager does) and every write is recorded as
`(name, contents, expected)`, so the order of the two writes, the whole text of each and the channel
each used are pinned; `src/tests/model_profile_body.rs` reads a save's body on its own, with the file's text
handed in and no manager; `tests/listen.rs` reads `Listen` and `Hosts` from an INI text and a tempdir
and builds the machine's names from a host name and a `resolv.conf` fixture, never the real host name
nor the real `/etc/resolv.conf`, and `tests/origin.rs` drives the `Host` guard and the payload cap
through `router_with_session` and `router_with_session_and_hosts`
(a name list the test hands, the whole list, as `[Bff] Hosts` gives it) with the same fake manager,
and the re-read of the machine's names through `router_with_session_and_host_source`, whose source
the test changes (`a_domain_that_arrives_after_the_start_is_answered`,
`a_fixed_hosts_list_never_reads_the_machine`);
`tests/pai_bff_binary.rs` runs the binary with
`PRIVATE_AI_DATA_ROOT` on the child and an ephemeral port, SIGTERM and SIGINT included; `tests/node.rs`
drives `GET /api/node` through `router_with_session_and_versions_dir` with a versions directory of the
test (a tempdir, never a real install) and a fake manager it asserts is never called;
`tests/node_devices.rs` drives `GET /api/node/devices` through `router_with_session` over a fake manager
client whose `devices()` answers a fixed list and a fixed host inventory (numbers no real host has, so a
document carrying them carries the fake's answer), is delayed past the route's bound for the 503, and
pins the principal of each connect, never a bus, pipe, PAM, LogonUser or an engine;
`tests/server_profiles.rs` drives the five pool routes through `router_with_session` over the same
fake manager and a fake authenticator (27 tests, b535304): the session gate of all five and the idle
deadline each moves, the 403 that ends the session, the list as the manager's rows in its order, the
create's 201, its 400 that asks nothing, its 422 fields and the port's edges, the delete's 204 and its
409 naming the instance, the document of a used and of an unused profile with the record's own failure,
the save of the profile's own file answering `running` false, true on a state read that failed and true
on a record read that failed after the write, and the instance's Server route answering as before;
`tests/hf_files.rs` drives `GET /api/hf/files` through `router_with_session_and_hf` with a fake
`pai_core::hf::Fetch` (never the network, `curl`, PAM or a real repository) and asserts the argv the
bff's own runner builds, the cache window and the two-call bound; `tests/node_model_files.rs` drives
`GET /api/node/model-files` through `router_with_session` over the fake manager's `model_files()`,
pinning the principal of the connect and the document as the manager answered it;
`src/tests/deps_lint.rs` keeps the GUI
packages (Slint) out of its dependency tree. It is in the Windows GNU type check ("Commands" in
[AGENTS.md](../../AGENTS.md#commands)); nothing of it has run on Windows.
