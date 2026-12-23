# Architecture

The map of the framework's components, how they talk, who may do what, and what data each one owns;
then the design records. Kept by the `architect` agent (`.opencode/agents/architect.md`). It points to
the guides that hold the details rather than copying them: when this page and a guide disagree, the
guide and the code win, and this page is fixed. It is not a changelog: how a slice was built and
reviewed is in `git log`; a built record keeps what exists and why, its decisions, rulings, rejected
options, trust boundaries and open points.

Drawn views of this page: [docs/architecture/infrastructure.html](docs/architecture/infrastructure.html)
(deployment) and [docs/architecture/system.html](docs/architecture/system.html) (components and flows).

Part 1 is the node: what runs on one machine, and the design records behind it, built unless the
heading or the Status line under it says otherwise. Part 2 is the design of `PLAN.md` step 14 (R13, a director), accepted by the
user (2026-11-15, revised 2026-11-21 and 2026-11-22), not built.

## Part 1: the baseline

### Components

```text
  browser ──HTTP (plain)─────> pai-bff ─┐                     ┌─> llama.cpp@<id>  (Linux unit)
                                (fe/)   │  D-Bus + polkit     │   llama.cpp_<id>  (Windows service)
  pai (CLI) ────────────────────────────┴─────────────────> pai-manager ──systemd / SCM──┘
                                           named pipe + ACL   (root / LocalSystem)
                                                                  │ reads, writes
  API client ──HTTP──> pai-gateway ──HTTP──> the instances        v
                         (GatewayConfig from the manager)  the engine's instance files
  pai-bff ──unix socket──> pai-manager observer ──> the journal (Linux)
  pai-bff ──unix socket──> pai-gateway's routing table (Linux; designed, GS111)
```

| Component | What it is | Runs as | Guide |
| --- | --- | --- | --- |
| `pai-manager` (`crates/manager`) | The `private-ai-manager` service: lists, starts, stops the engine instances, reads and writes their files, runs every content check, decides who may do what. Keeps no state of its own beside its records: the service manager's state is the truth | root (Linux), LocalSystem (Windows); not on macOS | [crates/README.md](crates/README.md#through-the-manager-linux-windows) "Through the manager" |
| Engine instances | One OS service per instance id: `llama.cpp@<id>.service` (template unit shipped by the `llama.cpp` package), `llama.cpp_<id>` on Windows (created by the manager). Each runs `pai-manager run-instance <id>`, which reads its render (`launch@<id>.ini`, `models@<id>.ini`) and runs llama-server | `private-ai` (Linux, in `render`, `video`), `NT SERVICE\llama.cpp_<id>` (Windows) | `PLAN.md` step 1, [installer/AGENTS.md](installer/AGENTS.md) |
| `pai-bff` (`crates/bff`) + `fe/` | The web service: the API and the embedded React web UI. Plain HTTP on `bff.ini`'s `[Bff] Bind` and `Port` (all interfaces, localhost, or interfaces by name, one socket per address: "Bind addresses as a choice, and a dynamic port"), every request under a `Host` guard, sign-in checked by the manager | `private-ai-bff` (static system user, sandboxed), `NT SERVICE\private-ai-bff` | [crates/bff/README.md](crates/bff/README.md) |
| `pai-gateway` (`crates/gateway`) | The OpenAI-compatible gateway in front of the instances: API keys, balancing, a queue, metrics; its keys, instances and models from the manager's `GatewayConfig`. Linux only, shipped disabled, switched by `SetGatewayEnabled` ("The gateway (R11") | `private-ai-gateway` (static system user, sandboxed) | [crates/README.md](crates/README.md) "The gateway" |
| `pai-manager observer` | A second role of the manager's binary: reads the journal for the log screen and samples the node's usage into `metrics.db`, answering the bff alone ("LV: the log screen, read by a small observer service") | `private-ai-observer` (in `systemd-journal`, no network); Linux only | [crates/README.md](crates/README.md) "The observer" |
| `pai` (`crates/cli`) | The command line: a client of the manager on Linux and Windows, spawns llama-server itself on macOS; `pai web` opens the web UI (the GUI `pai-config` was removed in 2.99.1: "Removing pai-config") | the user | [crates/README.md](crates/README.md) |
| `pai-core`, `pai-app` | Shared libraries: paths, INI, checks (`checks.rs`), the manager client (`client`); `pai-app` the command line's logic | (linked) | [crates/README.md](crates/README.md) |

Packages (R12, `PLAN.md` step 11): the engine is its own package at its own version (`llama.cpp`
with the instance unit, the runtimes `llama.cpp-rocm|cuda|vulkan`, and on Linux the ROCm runtime
`private-ai-rocm-<dist>` that `llama.cpp-rocm` and `strata-hip` link to; on Windows llama.cpp's own MSI,
which owns the instance services' lifecycle on repair and uninstall). The framework's
`private-ai-framework-core` (manager, the observer's units, D-Bus and polkit policies, sysusers),
`-bff`, `-cli`, `-gateway`; on Windows one framework MSI (no gateway, no observer). macOS: split
`.pkg`, no manager, no bff. Details: [docs/build-packaging.md](docs/build-packaging.md),
[installer/AGENTS.md](installer/AGENTS.md), the Linux system files in `xtask/src/linux/system_files.rs`.
Designed, not built: Strata as a second engine of the same manager (`strata@<id>.service`, `/etc/strata/`, the packages
`strata`, `strata-hip`, `strata-cuda`): "Strata as the second engine" below.

### Interfaces

- **Linux: D-Bus `org.privateai.Manager1`** on the system bus. Only root owns the name, everyone may
  send to it; polkit decides in each call (`dbus_policy()`, `polkit_policy()` in
  `xtask/src/linux/system_files.rs`). The caller is its unique bus name.
- **Windows: the named pipe `\\.\pipe\private-ai-manager`**, remote clients rejected, network logons
  denied by its SDDL; SYSTEM and Administrators full, interactive users and the bff's service SID
  read and write (`PIPE_SDDL` in `crates/manager/src/manager/windows.rs`). The caller is the SID of
  the client's token.
- **The manager protocol**: one request, one reply; on the pipe a u32 little-endian length and a JSON
  body of at most 1 MiB, the D-Bus method and error names (`crates/core/src/client/pipe.rs` header,
  the server in `crates/manager/src/manager/pipe.rs`). The verbs are listed in
  [crates/README.md](crates/README.md#through-the-manager-linux-windows): the unauthenticated reads,
  the guarded verbs, their `<Method>As` forms for a user the bff vouches for ("Acting for a signed-in
  user"), `Authenticate`, the compare and swap `WriteFileIf` ("Saving the server file from the web")
  and `Version`, which answers the framework version and `manager::pipe::PROTOCOL` (17 at this
  writing; the constant's doc comment is the ledger of each bump). The retired verbs
  `SetModelProfile`, `SetServerProfile` and the association verbs left with `assignments.ini` (IP4f,
  3a378163). The client works over any `Read + Write` stream.
- **The bff's HTTP API**: the routes and error shape `{key, args}` in
  [crates/bff/README.md](crates/bff/README.md); the contract the web UI is built against in
  `fe/briefs/api-contract.md`.
- **The observer's socket** `/run/private-ai-observer.sock` (Linux): mode 0660, group
  `private-ai-bff`, the peer checked by `SO_PEERCRED`; each request names the signed-in user, answered
  only while that user is in `pai` ("The observer (Linux)").
- **The gateway**: OpenAI-shaped HTTP for API clients, a bearer key unless the node holds none ("No
  key, no header"); it pulls `GatewayConfig` from the manager every 5 s. Designed (GS111): a second,
  local socket `/run/private-ai-gateway/admin.sock` answering the bff alone (`SO_PEERCRED`) its routing
  table for the web UI's synopsis ("The routing synopsis for the web UI").
- **The instance files**: written only by the manager, read by the instances and through the manager by
  its clients; each file, its writer, readers and mode: [DATA-MODEL.md](DATA-MODEL.md#21-where-each-file-is-who-writes-it-who-reads-it).

### Identities and trust boundaries

| Identity | Holds | Trusted for |
| --- | --- | --- |
| The manager (root, LocalSystem) | Every right on the machine | Everything; the one authority over the instance files |
| `private-ai` / `NT SERVICE\llama.cpp_<id>` | Reads the instance files (group `private-ai`, mode 0640 for `server@<id>.ini`), its models and state | Running one engine; reaches no manager call that changes anything |
| `private-ai-bff` / `NT SERVICE\private-ai-bff` | No file but `bff.ini`; the manager's unauthenticated reads; no right of its own | Reads; asking the manager to check a password (`Authenticate`); naming the signed-in user on guarded calls (the `As` methods), the manager re-checking that user's `pai` membership at each call. The manager answers both only to this account ("Acting for a signed-in user") |
| `private-ai-gateway` | No file it writes; the manager's `GatewayConfig`, answered only to this account | Relaying API clients to the instances, after their key |
| `private-ai-observer` | The system journal, read only (`systemd-journal`); its own `metrics.db`; no network, no device | Answering the bff alone (socket group, `SO_PEERCRED`) the four logs, masked, and the node's samples, for a current `pai` member ("LV") |
| A desktop user | Their own tree (`settings.ini`, `bench.db`) | `control` (start, stop, restart) in the active session without a password (Linux), as an interactive user (Windows) |
| An administrator | | `configure` (write a file, start at boot, read the API key) |
| A member of `pai-automation` | Nothing of its own | `control` and `tune` (model profiles: write, create, copy, delete the section; an instance profile's per-model entries: write, add, remove) with no password, from any session ("Unattended clients") |

**Who is an administrator** (user, 2026-11-15, `PLAN.md` step 10 slice 6): a member of the group `pai`,
created empty by the packages, on every client. On Linux the shipped action `configure` defaults to
`no` and the rules file `50-private-ai.rules` answers `auth_self_keep` to a member of `pai`, `no` to
everyone else (`polkit_policy()`, `polkit_rules()` in `xtask/src/linux/system_files.rs`;
`subject.isInGroup`, [polkit(8)](https://polkit.pages.freedesktop.org/polkit/polkit.8.html)). On
Windows `configure` is a token in `pai` or the local system account, and an Administrators member
outside `pai` gets `control` only (`allowed` in `crates/manager/src/manager/windows.rs`). The web UI
is for administrators only: a sign-in succeeds only for a `pai` member.

The accepted Linux change is recorded below in "Headless `configure` and `tune` for `pai`".
The installed rule still challenges `pai` on `configure`, and on `tune` unless the caller
also qualifies for the automation grant.

The web sign-in: `Authenticate(user, password) -> (ok, can_configure)` in the manager, answered only
to the bff's account (`Authority::is_bff`: the bus name's uid on Linux, the service SID on Windows),
the password checked through PAM service `private-ai` (`crates/manager/src/manager/accounts.rs`) or
`LogonUser` (`windows/logon.rs`), `can_configure` from membership of `pai`; every route behind a
session calls the manager for the session's user ("Acting for a signed-in user", "Sign-in hardening").

Boundaries a call crosses: the browser to the bff (plain HTTP, a session cookie, on the address the
administrator set: the loopback by default, a LAN address and the wildcard served when chosen, with
every request under a `Host` guard that answers only this bff's names); an API client to the gateway
(plain HTTP, an API key); the bff, the gateway and `pai` to the manager (the bus or the pipe, the
caller identified by the OS, never by anything it sends); the bff to the observer (a unix socket,
`SO_PEERCRED`); the manager to systemd or the SCM; the instance to its files and GPUs. A browser on
another machine is chosen, not default: the sign-in password and the cookie cross that wire in clear
(no TLS in the bff, no `Secure` on the cookie), which is what the administrator accepted when they
chose it (2026-11-17).

### Data and where it lives

Every file and database, its owner, writer, readers, path and mode, the start-time migrations and the
invariants: [DATA-MODEL.md](DATA-MODEL.md). Kept here, as a decision only: web users' shared state
(preferences, `bench.db`, tokens) is decided machine-wide, its place not planned (`PLAN.md` step 10).

### Sign-in hardening (SI, PLAN.md step 10 item 6's leftovers): built 2026-12-03 (SI2, SI4 12c0dd75; SI1 d51935f2; SI3 after them)

Built: SI1 d51935f2, SI2 and SI4 12c0dd75, SI3 dc44c57f. SI2 was checked by a real sign-in (user, 2026-12-03, 21e85952); SI3's call site and SI4 run only on Windows and are
type-checked there, never run.

The boundary: anyone who can reach an address the bff listens on (`[Bff] Bind`, the LAN on this node) may `POST /api/session`; the bff is
the only account `Authenticate` answers; the manager checks the password as root or LocalSystem
(`crates/bff/src/session.rs`, `manager/accounts.rs`, `windows/logon.rs`, `action_log.rs`). No protocol change and no
user decision in any slice.

| Finding (before the slices) | Ruling |
|---|---|
| An abandoned or timed-out check kept its thread (a `spawn_blocking` task cannot be aborted) and the D-Bus and pipe calls had no bound | SI1 |
| No cap across user names: the only key was (lowercased name, address) | SI1 |
| `PAM_USER` not read back: membership looked up, and the session named, by the typed name | SI2 |
| `PAM_MAXTRIES` an error: 503, recorded nowhere | SI2 |
| `.\user`, `HOST\user` (Windows): their own counters, and `.\user` could pass `LogonUserW` and not be found by `NetUserGetLocalGroups` | SI3 |
| `private-ai-manager.log` uncapped (Windows), any local user's refused call appending to it | SI4 |
| UPN spelling: fails closed at membership (the API documents only `User` and `DOMAIN\User`) | Excluded |
| `PAM_RHOST` unset; the password not zeroed | Excluded |

**SI1, the bound and the address cap (bff, every OS).**
- A `tokio::sync::Semaphore` of 8 permits, in `Sessions`; the owned permit moves INTO the blocking closure, so it is
  released when the check ends, not when the request does. Waiting, not refusing at once, because a wrong password
  holds its thread for PAM's failure delay.
- **The check belongs to a task, not to the request** (amended 2026-12-03 after the review: an aborted guess used to
  free its slots uncounted, and a later probe's delay told whether it was right). After the reservation, a
  `tokio::spawn`ed task owns the pair and address slots, waits for a permit, runs the check, records a 401 or 403,
  frees the slots and only then sends the outcome to the handler. The handler waits `sign_in_timeout` from the
  reservation, then answers 503 `session-unavailable`.
  - No permit by that deadline: the check never starts, the slots are freed uncounted (nothing was asked).
  - A STARTED check holds its slots to its end and its answer counts, whether or not anyone still waits. Freeing it
    at the bound would be an oracle: queued to start just before the deadline, a right password answers in time and
    a wrong one is an uncounted 503. `Unavailable` or a panic frees uncounted.
  - The handler, not the task, inserts the session and clears the pair on a success. Aborted or late: no session,
    nothing cleared, nothing counted.
  - A hung PAM or manager keeps its slots (429 for that pair at 5, that address at 10) and its permits (503 for
    everyone at 8) until the manager restarts. Fails closed; accepted, since sign-in cannot work then anyway.
- Per address, over every user name: at most 10 in `WINDOW` (60 s) of 401s, 403s and checks in flight together; the
  next is 429 `session-too-many-attempts` with the seconds until the oldest leaves, checked before a pair entry is
  created, so it also bounds the map. A success clears the pair and never the address (a valid account would reset a
  spray). A 429 and a 503 whose check never started add nothing.
- Accepted, no per-address share of the permits: at PAM's 1 to 3 s per failure (`pam_fail_delay(3)`) 8 permits serve
  160 to 480 checks a minute, so keeping them all busy takes at least 16 addresses. Accepted: a proxy or NAT shares
  one count; an attacker with many addresses (IPv6 included) is held by the 8 permits and the OS's own lockout only.

**SI2, PAM's verdict (manager, Linux).** After `pam_authenticate` and `pam_acct_mgmt` succeed and before `pam_end`,
`pam_get_item(PAM_USER)` (item 2) is read: anything but the typed name byte for byte, null or a failed read included,
is `Ok(false)` ("following authentication, PAM_USER identifies the local entity that gets to use the service", and a
module may map it). Refused rather than adopted: adopting it needs the canonical name in the reply, and no stack
shipped here maps it. `PAM_MAXTRIES` (11) joins the refusals. A refused mapped name reads as a wrong password. A pure
`verdict(status, step, text, typed, pam_user)` holds the rule.

**SI3, one name per local account (bff, Windows).** `account_name(typed, computer)`: `.\x` and `<computer>\x` (ASCII
case aside) become `x`, only when `x` is not empty and holds neither a backslash (else `.\.\x` would fold to `.\x`)
nor an `@` (the manager reads a bare `a@b` as a UPN). `computer` is `COMPUTERNAME`; unset, only `.\` is folded. The
result keys the pair, is sent to `Authenticate` and names the `Identity`. Applied under `cfg(windows)` only. A
spelling not folded gets its own pair counters but shares SI1's address cap, so the cap, not the folding, is the
guarantee.

**SI4, the log's cap (manager, used on Windows).** `FileActionLog::record`, under its lock: at 10 MiB or more the file
is renamed to `private-ai-manager.previous.log` (replacing it) before the append; a rename that fails (a reader holds
it) appends and is tried again at the next record. A record is never dropped for the cap, so the cap is best effort:
a user who keeps the file open without `FILE_SHARE_DELETE` blocks the rename (accepted). Accepted: a flood of refused
calls can rotate older records away (20 MiB kept).

**Excluded.**
- `PAM_RHOST`: needs `Authenticate(sss)` on both transports to improve one log field; no shipped module decides on it.
  Reopen if a node's stack uses `pam_access` by host.
- Zeroing: Microsoft asks for `SecureZeroMemory` after `LogonUserW`, but the same password stays in the HTTP body, the
  JSON value, the D-Bus or pipe message and the bus daemon; wiping the last copy alone buys nothing measurable. Reopen
  when the transport can be wiped whole.
- UPN resolution: directory lookups for a case already refused. A domain member uses `DOMAIN\user`.
- `Secure` and `__Host-` on the cookie: only with HTTPS, not served; plain HTTP on the LAN stays the larger exposure
  (accepted by the user 2026-11-17).
- "Access this computer from the network" denied by a hardened baseline: the administrator's policy, refused closed
  (`ERROR_LOGON_TYPE_NOT_GRANTED`).

Sources: Linux-PAM `_pam_types.h` (the numbers) and `pam_get_item(3)` (PAM_USER); Microsoft `LogonUserW`,
`NetUserGetLocalGroups`; tokio `spawn_blocking`. The limits 8, 10 and 10 MiB are choices, not measured.

### Acting for a signed-in user (step 14 slice 0 and step 10 slice 6b part 3)

Designed 2026-11-15, **built** 2026-11-16 (adab61c the core, 1d2e12c the pipe, b2f3777 D-Bus, c03d911 and 4216745
the log, eff112d the bff's connect); the Windows side is type-checked only. One design serves both: the bff names the
signed-in user on each guarded call, and the director will later name its user the same way (Part 2, slice 4).

**The model.** The manager's core takes, for a guarded call, a `Requester { caller: Caller, principal:
Option<Principal> }` (`service.rs`), `Principal(String)` a user name some trusted caller vouches for. `Caller` stays
the transport's identity (bus name, token SID); the principal is never folded into it, and a later enrolled peer is
one more kind of caller, not a third way to name a user.

**How it travels.** A principal is carried only by methods whose name says so, the same names on both transports
(the first six below; every guarded verb added since has its `As` form, `crates/README.md` "Through the manager"):

| D-Bus (`org.privateai.Manager1`) | Pipe request | Reply |
| --- | --- | --- |
| `StartAs(s principal, s id)`, `StopAs`, `RestartAs` (same) | `{"method":"StartAs","principal":"alice","id":"default"}` | as `Start` |
| `ReadFileAs(s principal, s name) -> (b exists, s text, b withheld)` | `{"method":"ReadFileAs","principal":..,"name":..}` | as `ReadFile` |
| `WriteFileAs(s principal, s name, s contents, b keep_api_key)` | `{"method":"WriteFileAs","principal":..,"name":..,"contents":..,"keep_api_key":..}` | as `WriteFile` |
| `WriteFileIfAs(s principal, s name, s contents, s expected)` | `{"method":"WriteFileIfAs","principal":..,"name":..,"contents":..,"expected":..}` | as `WriteFileIf`: `Changed` when the file's bytes are not `expected` |
| `SetBootEnabledAs(s principal, s id, b enabled)` | `{"method":"SetBootEnabledAs","principal":..,"id":..,"enabled":..}` | as `SetBootEnabled` |
| `Version() -> (s version, u protocol)` | `{"method":"Version"}` | `{"ok":{"version":"<framework>","protocol":<n>}}` |

`ListInstances`, `Status`, `BootEnabled` and `Authenticate` get no `As` form: they need no right, or answer the bff
alone. On the pipe a `principal` field on any other method is `BadRequest`, and an `As` method without one is
`BadRequest` too (a manager older than protocol 1 ignores unknown fields, which is why the principal travels in the
method's name).

| Option for the principal | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. New `<Method>As` methods, same names on both transports** | Six one-line methods per face; the existing methods and every desktop client untouched | None found: an old manager answers `UnknownMethod` (D-Bus) or `BadRequest` (pipe), so the principal can never be dropped | **Chosen** |
| B. An extra argument on the existing methods | Every client changes at once; an empty string as "no principal" is a sentinel | A mixed install fails every call | Rejected |
| C. An `a{sv}` options dict (D-Bus), an optional field (pipe) | One generic shape | An older pipe server ignores the unknown field and runs the call as the bff: safe today only because the bff has no right, silent escalation the day it gets one | Rejected |
| D. A ticket the manager issues at `Authenticate`, sent instead of a name | Session state in a manager that keeps none; lost at its restart | A compromised bff could act only for users who sign in while it is compromised, but it captures their passwords then anyway | Not now |

**Who may send a principal.** Only the bff's account, as for `Authenticate` (`Authority::is_bff`: the uid behind the
bus name, `GetConnectionUnixUser`, against `private-ai-bff`'s, both looked up per call; on Windows the connection
token's SID against the bff's service SID). Anyone else sending an `As` method is refused `NotAuthorized` before
anything else is asked, logged, and nothing is done: refused, never downgraded to a call as the sender.

**What the manager checks for a principal**, in this order, each failure `NotAuthorized` with nothing done and the
later checks not asked:

1. the caller is the bff (above);
2. the name is well formed: 1 to 256 bytes (the bff's own `MAX_USER_BYTES`), no control character (so no NUL, no
   newline in a log line);
3. the principal is a member of `pai` **now**: `PasswordChecker::is_member(principal)`, the same lookup
   `Authenticate` uses, at every call, never cached by the manager, never taken from the bff. Linux: `getgrouplist(3)`
   over NSS (`accounts::group_names`); Windows: `NetUserGetLocalGroups` with `LG_INCLUDE_INDIRECT`
   (`windows/logon.rs`). A failed lookup or an unknown account is false.

Both `control` and `configure` need membership (the web UI is for administrators only, user 2026-11-15), so the
action does not change the answer; a principal's `ReadFileAs` of an instance file is never withheld. polkit is never
asked for a principal: its subjects are a process, a session or a bus name
([polkit Authority interface](https://www.freedesktop.org/software/polkit/docs/latest/eggdbus-interface-org.freedesktop.PolicyKit1.Authority.html),
"Subject"), and the only one at hand is the bff's, so asking would authorize the bff, not the user. The password
polkit's `auth_self_keep` would ask was checked by the manager at sign-in; the session (30 minutes idle) stands in for
polkit's keep. (The group `pai-automation` and the right `tune` came later: "Unattended clients".)

**A principal call does not need the bff's own rights**, and the bff keeps none: the right is the pair (the bff's
account, a current `pai` member). Requiring both would mean granting the bff `control`/`configure` on its own, which a
call without a principal could then use.

**Fail closed.** A user removed from `pai` is refused at their next call, and the bff ends that session at the first
refusal: the route answers 403 `session-not-administrator` and the same cookie is then 401 `session-required` (user,
2026-11-16, reversing this design's earlier "the session lives on"). Only the manager's `NotAuthorized` ends it; an
unavailable or slow manager, an unknown instance or any other failure keeps the session. A deleted account fails the
lookup. A site caching NSS (`nscd`, `sssd`) delays a removal by that cache's lifetime (nscd.conf(5), sssd.conf(5)): the
manager adds no cache of its own. An old manager refuses every `As` method (the bff answers 502 `client-other`); the
Linux packages pin `-bff` to `-core` at the same version and Windows ships one framework MSI, so that skew needs a
broken install.

**Version.** `Version` needs no right; `version` is the manager's framework version, `protocol` an integer that grows
with each additive change (1 = the `As` methods and `Version`; 2 = `WriteFileIf` and `WriteFileIfAs`; the running
ledger is `manager::pipe::PROTOCOL`'s doc comment; the TLS major of Part 2 rides in ALPN). The client side is an
inherent method on `DbusClient` and `PipeClient`, not on `ManagerClient`: `version() -> Result<Option<ManagerVersion>,
ClientError>`, `None` for a manager older than the method (D-Bus `org.freedesktop.DBus.Error.UnknownMethod`; pipe
`BadRequest`, after which the server has closed the stream and that client is spent). The bff does not call it
(same-version packages); the director will.

**The log of who acted.** Every guarded call, done or refused, writes one record through a seam (`Manager::with_log`,
an `ActionLog` trait): `action`, `target` (id or file name), `caller`, `principal` (`-` when none), `outcome` (`ok`,
`refused`, or the error name). Values are written with Rust's `{:?}` quoting, so nothing in a name can forge a record;
never a password or file contents. A sink never fails a call: a record it cannot write is lost, the action stands
(`crates/manager/src/manager/action_log.rs`). Linux: one line on stderr, which the unit sends to the journal. Windows:
one append per record to `%ProgramData%\private-ai\logs\private-ai-manager.log` (`FileActionLog`), the manager
creating `logs\` at its first record, which inherits the protected DACL the framework's MSI puts on
`%ProgramData%\private-ai` (SYSTEM and Administrators full, Users read: `MachineDataRoot` in
`installer/private-ai-framework.wxs`), so any local user reads the records, only SYSTEM and Administrators write them,
and a user cannot pre-create `logs\` to redirect the manager's writes. The file outlives an uninstall; it rotates at
10 MiB (SI4 above). A literal format, not a strings-file text, since administrators and scripts read it.

**The client and the bff.** `ManagerClient` is unchanged; `DbusClient` and `PipeClient` have `acting_for(user)`, a
client bound to a principal whose guarded methods send the `As` forms, so `pai` and `pai-app` change nothing. The
bff's `Connect` is `Fn(Option<&str>) -> Result<Client, ClientError>` (`crates/bff/src/lib.rs`). The rule for routes:
**every route behind a session connects as the session's user** (`Sessions::current`, never a name from the request),
so a removed member is refused at once; the session-gated reads that need no right of the user (`/api/version`,
`/api/instances`, GET boot: 401 `session-required` with no session, checked with `Sessions::peek`, which moves no idle
deadline; user 2026-11-19) and the authenticator connect with `None`, as the bff. A route added behind a session
follows the same two rules: connect with the session's user, end the session on `NotAuthorized`.

**As built.** A signed-in route's `NotAuthorized` is 403 `session-not-administrator` (`control.rs` `action_failure`);
`client-not-authorized` is the 502 of a read that connects as the bff (the instances list, the boot read:
`control.rs` `read_failure`). A write's time limit turns on one fact, an atomic shared by the handler and its blocking
task: while the write was never asked, a time limit or a dead stream is 503 `client-unavailable` (the task then never
writes); from the moment the write was sent it is 504 `client-timeout` (the outcome unknown). `crates/bff/README.md`
and `crates/README.md` "Through the manager" carry the built shapes.

**Trust boundaries crossed.** Browser to bff: the session cookie. Bff to manager: the kernel's peer identity (bus uid,
pipe token) authenticates the bff; the bff vouches for the principal; the manager re-checks the principal's group
itself. If compromised: the bff can act as any current `pai` member by naming them (accepted by the user, 2026-11-15:
"the bff vouches"), never as anyone else and never beyond that member's rights; a local user who is not the bff gains
nothing (every `As` call refused and logged); a `pai` member, what they can already do from the desktop.

Later, not needed now: the manager returning the canonical account name at `Authenticate` (PAM may fold case: a
mismatch is refused by SI2).

### Slot snapshots at a stop (step 10 slice 9b)

Designed and accepted by the user 2026-11-16 (the 5-minute budget below; the restore at start as slice 9d); built the
same day (05a315f to 17a66a0). Linux and the core tested; every Windows part type-checked only, and the save never
timed against a real conversation. Requirement: with `SaveStateOnShutdown` on, a stop or restart saves the slot
snapshots first, whoever asks (the web UI, `pai`, `systemctl`, the SCM, a reboot).

Before 9b only the client saved (`pai-app` `slot_state::save_all`, before asking the backend to stop), so under the
manager a stop through `systemctl`, the SCM or a reboot saved nothing.

**Options.**

| | (a) the manager saves in `Stop`/`Restart` | (b) the instance saves at its own stop | (c) the clients keep saving (bff gets a copy) |
| --- | --- | --- | --- |
| Stops covered | only those through the manager; not `systemctl`, the SCM, a reboot | every stop of the service, reboot included | only the clients' own |
| Who calls llama-server | root / LocalSystem over loopback; prunes, as root, a folder the service user owns | the service's own account, its own server | each client |
| Which port and folder | `server@<id>.ini` now, which may differ from what runs | the launched argv: exactly what runs | as (a) |
| Request timeouts | the manager call blocks for the save: every client needs a limit above an unmeasured save | the stop is a job; the call returns once accepted, the existing 5 s fit | the bff's call blocks for the save |

**Chosen: (b).** The only option that covers reboot and `systemctl stop`, takes the port and folder from what is
running rather than from a file that may be ahead of it, adds no privilege (llama-server already writes the file as
the service account), and keeps every manager call a short job submission.

**As built.**

1. **One save leg in `pai-core`** (`slot_save.rs`, `http.rs`): `save_all(port, dir, budget)` with one deadline for the
   whole run (each request's connect, write and read get what is left); **save then rename**: the save asks for
   `<stem>.llamastate-partial` and renames it to `<stem>.llamastate` on success, removing it on failure, so a save cut
   short never destroys the previous dump (the partial name passes llama.cpp's `fs_validate_filename`, and its
   extension is not `llamastate`, so the restore never picks it). `slot_target(args)` reads llama-server's argv: no
   `--slot-save-path` is `None` (the feature was off at launch, whatever the file says now), no `--port` is
   `server_cfg::DEFAULT_PORT`. `SAVE_BUDGET` (240 s) is the one constant every caller passes; `pai-app` keeps a thin
   wrapper so macOS behaves as before. A missing state folder saves nothing. The prune keeps the dump of every model
   the server reports loaded, saved or not (9d widened it: below).
2. **Linux: `ExecStop=`.** The instance unit has `ExecStop=<manager> save-slots %i` and `TimeoutStopSec=250`
   (`xtask/src/linux/system_files.rs` `instance_unit`; 300 before the amendment below). `save-slots` reads `$MAINPID`
   (unset when systemd knows the main process already exited, so a crash saves nothing) and its
   `/proc/<pid>/cmdline`, writes one line per model to the journal, and always exits 0. systemd runs `ExecStop=` only
   after a successful start, as the unit's `User=`, and bounds each command by `TimeoutStopSec=`
   ([systemd.service(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html)). `RestartUnit`
   and shutdown go through the same stop.
3. **Windows instance** (`windows/entry.rs` `instance_main`): accepts Stop and Preshutdown while running, reports
   `StopPending`, saves on a worker thread with the target from the spawned `Command`'s args, raises `dwCheckPoint`
   every 2 s under a `dwWaitHint` of 10 s
   ([SERVICE_STATUS](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_status): a hint
   passing without a new checkpoint lets the SCM assume a failure), writes one line per model to
   `llama-server@<id>.log`, then kills the child. The control handler only signals (the SCM wants it back within 30 s,
   [HandlerEx](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nc-winsvc-lphandler_function_ex)). The
   manager's own service accepts Stop only: it has nothing to save.
4. **Windows preshutdown timeout**: `PRESHUTDOWN_TIMEOUT` (300 s, `ChangeServiceConfig2W`
   `SERVICE_CONFIG_PRESHUTDOWN_INFO`) set at creation, at each sync and again at every start (a refusal there
   ignored). The default is 10 s since build 15063
   ([SERVICE_PRESHUTDOWN_INFO](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_preshutdown_info)),
   too short for a GiB write; plain shutdown gets about 20 s, so it is not the path (HandlerEx, Remarks).
5. **Windows restart** (`windows/scm.rs` `restart`): answers once the stop is accepted; a detached thread polls the
   state up to `RESTART_STOP_WAIT` (300 s) and starts the service, the same meaning as systemd's job. A per-instance
   `RestartGate` (a generation counter, `windows.rs`): `stop` raises the generation before `ControlService`,
   `restart` takes a new one after its own stop, and the thread starts only while its generation is current, so a Stop
   or a newer Restart during the wait stands. A start that fails, or a stop that outlasts the wait, is one record
   `action="restart_start"` on the manager's action log. The thread dies with the manager process: a manager stop
   during the wait leaves the instance stopped, with no record.
6. **Clients**: `server_control::client_saves_snapshots` is true only for `Backend::Direct` (macOS): under the manager
   the instance saves, and a second save would write the same GiB twice. The bff's stop and restart stay job
   submissions under its 5 s manager timeout; the save shows as `deactivating`.

**Budget** (a preference; no save time is measured): 240 s for the save, `TimeoutStopSec=250` (300 before "Amendment:
a stop that ends after the save") and a Windows preshutdown timeout of 300 s. A stop, a restart and a reboot can then
wait minutes while a snapshot is written (about 4.4 GiB at 128k tokens, `AGENTS.md`).

**Trust and failure.** The save crosses one boundary, loopback HTTP from the service's account to its own
llama-server, unauthenticated (the framework passes no `--api-key`; a preset carrying `api-key` would make the
children refuse the save with 401, logged, the stop going on). It sends no secret. A local process that took the port
after a crash could answer, but a crash leaves `$MAINPID` unset (Linux) or ends the Windows loop before any save.
Fails closed toward stopping: an unreachable server, an error reply, a full disk or the budget passing log a line and
the stop proceeds; a helper that hangs anyway is killed by `TimeoutStopSec=` or the preshutdown limit. The dump of a
model that failed is the previous one, untouched. The manager gains no code path and no privilege; nothing new is
reachable from the bff.

**Open.** (ii) The MSIs stop instances with `Stop-Service` (`installer/msi-stop-instances.ps1`,
`msi-remove-instances.ps1`), which waits for the stop, so a repair, upgrade or uninstall can wait up to the budget
while snapshots are written. (iii) The first real run times a save and sets `SAVE_BUDGET` and the limits from it.
(Point (i), the client's restore under the manager, was closed by 9d.)

### Amendment: a stop that ends after the save (PLAN.md step 1, "A stop that hangs"; decided 2026-12-02): built (S2 8cc3995c), the check S3 open

**What was seen.** Three Linux stops (2026-11-23, 2026-11-25 twice) ran out `TimeoutStopSec=300` and systemd sent
SIGKILL. Each time the router's child had exited, and the router sat in D state paging its swapped-out heap back in
(411 to 414 MB swap peak) on a busy disk. A stop with less memory pressure ended in 1 s.

**Where the time goes** (llama.cpp v1.1.0, `tools/server/server.cpp`, `server-models.cpp`). On Linux `run-instance`
execs llama-server, so the unit's main process is the router. The unit runs `ExecStop=save-slots` first, then systemd
sends SIGTERM to the cgroup (`KillMode=control-group`). The router then runs `clean_up` (`unload_all`, which waits for
every child, the monitor force-killing one after its 10 s `stop-timeout`; `llama_backend_free`) and the GPU runtimes'
static destructors, each touching a heap that is in swap. Nothing after SIGTERM matters to us: the snapshots were
written before it, and the kernel driver frees GPU memory when the process dies. `TimeoutStopSec` bounds each
`ExecStop=` AND the wait after SIGTERM (systemd.service(5), "TimeoutStopSec="), so a stop could last 300 s of save
plus 300 s of cleanup.

**Options.**

| Option | What it does | Costs and risks |
|---|---|---|
| A. A shorter `TimeoutStopSec` | systemd kills sooner | The same value bounds the save (`SAVE_BUDGET` 240 s): a short one cuts the snapshots. Rejected. |
| B. `KillSignal=SIGKILL` in the unit | no cleanup at all | Kills children with no exit command, every stop ends `failed` unless SIGKILL is clean; changes the engine's package. Rejected |
| C. `save-slots` ends the stop: SIGTERM to `$MAINPID` after the save, a grace, then SIGKILL | the cleanup gets a bounded grace instead of 300 s | Framework-only. Dropped by the user's decision below |
| D. A patch: the router `_exit`s after `unload_all` | removes the teardown work that pages in | A rebase at every llama.cpp release; does not cover `unload_all` itself; may not be enough. Kept as the follow-up if S3 shows the SIGKILL at most stops |
| E. `run-instance` stays the parent (no exec) and handles SIGTERM | full control, the Windows shape | `$MAINPID` becomes ours: `save-slots`, `wait-ready` and the drift read all change; the most work for C's outcome. Rejected |
| F. `MemorySwapMax=0` on the unit | the heap never swaps | cgroup-wide: pressure turns into an OOM kill of a serving model instead of a slow stop. Refused by the user (2026-12-02) |

**Decision (user, 2026-12-02): systemd's own two windows, no new code in the manager.** systemd bounds each
`ExecStop=` command, then, separately, the wait after SIGTERM. `save-slots` keeps doing only the save inside its
`SAVE_BUDGET` of 240 s; the instance unit's `TimeoutStopSec` is 250 s, so the save keeps 10 s of margin and a router
not gone 250 s after its SIGTERM gets systemd's SIGKILL. The unit also carries `SuccessExitStatus=SIGKILL`
(systemd.service(5), "SuccessExitStatus=", Example 1), so that kill leaves the unit inactive, not failed. Side effect,
accepted: any SIGKILL of the router counts clean, so `Restart=on-abnormal` will not restart after it; a crash and an
OOM kill are unchanged. No llama.cpp patch, no `MemorySwapMax=0`, the save-slots stepper (C) dropped (user, the same
day). Windows is unchanged: `instance_main` already saves, then kills the child. S2 ships in llama.cpp's package, so
it lands with an engine install.

**Open: S3, the check** (user, 2026-12-02), read in the journal of the restart that installs the unit: the snapshot
lines, then the stop, with at most a SIGKILL 250 s after the SIGTERM, never 300, and the unit inactive, not failed. If
the kill shows at most stops, D comes back as a proposal. The 9-minute start under the same pressure is its own
finding in step 1.

### The restore at the instance's start (step 10 slice 9d): built 2026-12-03 (9d-1 46a6ea81, 9d-2 2b870874, 9d-3 797ca983, 9d-4 1f6990e6; Windows type-checked only)

Requirement (user, 2026-11-16, replaced in part 2026-12-03): under the manager every start of an instance (boot, the
web's Start, `pai`, `systemctl`) restores snapshots, only when the launch carried `--slot-save-path`
(`SaveStateOnShutdown`). "Which models start at boot is specified in the instance profile" (user, 2026-12-03): the
restore decides nothing about what is loaded. Every model the router loads at startup (`load-on-startup` in its
entry) gets its own dump back, if there is one and it matches; no other model is loaded, and its dump is left. macOS
keeps the client's restore (the newest dump).

**Facts it rests on** (llama.cpp v1.1.0):
- The state folder is the launch's (`<state root>/<instance id>` or the profile's `StateDir`), read from argv by
  `slot_target`. A `StateDir` shared by two instances mixes their dumps.
- The dump is named by the SERVED name (`assign::render_profile`: the profile's name, else its id), sanitized.
  Renaming a profile orphans its dump. Two served names that sanitize alike: such a dump is refused as ambiguous.
- The service account matches dump names against the running router's `GET /models`, which needs no read of the pool.
- `POST /slots/0?action=restore` would load an unloaded model (`proxy_post`, `is_autoload`); `&autoload=false` makes
  the router answer 400 instead, so the restore always sends it.
- `status.preset` is TEXT (the `[name]` section `common_preset::to_ini` writes); `load-on-startup` is read with
  `pai_core::flags`' rule (llama.cpp's four truthy values), the pool's `[*]` included. Startup loads begin after the
  router's setup, so they may still read `unloaded` when `/health` first answers 200.
- llama-server refuses a wrong magic or version, a truncated file, a prompt over the slot's context and invalid tokens,
  then CLEARS the slot (400). It cannot tell other weights of the same shape: the old KV would silently serve a
  different model; hence the sidecar below.

**Who runs it, Linux.**

| Option | For and against |
|---|---|
| A. `wait-ready`, once ready, starts `pai-manager restore-slots <id>` and exits without waiting | The start job ends when it did before; every kind of start is covered; same user and cgroup, so `KillMode=control-group` ends it; only the framework's `-core` ships it. **Chosen** |
| B. `wait-ready` (or a second `ExecStartPost=`) waits for the restore | Holds `activating` and `llama.cpp.target` for a whole load, bounded by `TimeoutStartSec`. Rejected |
| C. `run-instance` forks before its exec | Leaves llama-server a child it does not know. Rejected |
| D. A unit of its own, or the manager | Engine package, or boot and `systemctl` not covered, and root doing it. Rejected |

systemd kills what `ExecStartPre=` forks (systemd.service(5)) and states no such rule for `ExecStartPost=`; that the
helper survives was checked on this node (2026-12-03, 682dac9c, a transient user unit).

**Windows.** `instance_main` starts a thread after the spawn: `GET /health` every 2 s for at most 10 min, then the same
restore, its lines to `llama-server@<id>.log`. The stop path does not join it: the child's kill breaks its request.

**The restore** (`pai-core` `slot_restore.rs`): `restore_startup(ep, dir, budget)`; mtimes choose nothing.
1. `GET /models`: the models with `load-on-startup`, in the router's order, whose dump file is a regular file in the
   folder. None is silent. A name two listed ids share is one line and not restored.
2. Each is judged by its sidecar (3) before any wait; then `GET /models` every 2 s: a pending model that reads
   `loaded` is posted (4), one at a time, whichever loads first going first; a failed load (`value` `unloaded` with
   `status.failed` true) or `sleeping` is one line and dropped; `unloaded` and `loading` wait. Ends when nothing is
   pending or at the budget.
3. The sidecar `<stem>.llamastate-from`, written by the save, must equal the one computed now; missing or different is
   one line, nothing asked. It holds, from `status.preset`, the values of `model`, `hf-repo`, `hf-file`, `model-url`,
   `lora`, `lora-scaled`, `control-vector`, `control-vector-scaled` and the keys beginning `rope-` and `yarn-`, and the
   size and mtime of each local file these name (a split model: its first shard). Sampling, context, cache types and
   placement are left out: changing them and restarting is the normal use, and llama-server refuses what no longer
   fits.
4. `POST /slots/0?action=restore&autoload=false`, within one 900 s deadline for the whole run, loads included (a
   guess; 9b's open point iii). An error is one line, the dump stays, the next model goes on.

**Save-side rules** (`slot_save.rs`): a save of 0 tokens removes its partial and keeps the old dump; models with
`load-on-startup` are saved first; the prune keeps the dumps of every model `loading` and of every listed model with
`load-on-startup`, loaded or not; the old sidecar is removed before the dump's rename and the new one written after
it (temp, rename), so a crash leaves a dump with no sidecar, not restored; the prune drops a sidecar with its dump.

**Failure and races.** Nothing here can fail or delay a start: the helper always exits 0 and its spawn failing is a
line. A stop meanwhile: a model `loading` has no slot and its dump is kept; a restore being read finishes first, then
the save runs inside its 240 s; SIGTERM ends the helper with the cgroup. A client of a model that answers before its
restore keeps the slot busy; the restore then replaces that slot, losing that conversation's cache, not its answer
(accepted). An automatic restart after a crash restores the last clean stop's dump (harmless: the prompt is compared
token by token).

**Trust.** HTTP from the service account to its own router, as the save. No new verb, right, port or file outside the
state folder. A dump is written only by that account; whoever can write there already feeds llama-server. Unlike the
save's lines, the sidecar holds paths: it stays in the folder, not in the log.

**Accepted limits.** Slot 0 only, so `parallel` above 1 may save and restore another conversation than the last. **A
lazily loaded model gets nothing**, now or at its later load: restoring at a lazy load would need something resident
racing the very request that caused the load; it belongs in llama.cpp. Not now. Under the manager `pai control
start|restart` restore nothing (`client_saves_snapshots`). Framework packages only; the unit is untouched.

Checked 2026-12-03 on the CPU, outside the manager (llama.cpp 1.1.0+pai4, framework 2.99.3, a 0.6B model, no GPU
opened): 181 tokens saved and restored, the same prompt then took 161 of its 162 tokens from the cache, also through
`wait-ready`; after a `touch` of the weights' copy the restore refused in one line and the dump stayed. Not checked:
the save's and restore's time on a real conversation, Windows.

Sources: systemd.service(5), systemd.kill(5); llama.cpp v1.1.0 `tools/server/server-context.cpp` (SLOT_SAVE,
SLOT_RESTORE), `server-models.cpp` (`proxy_post`, `get_router_models`), `src/llama-context.cpp`
(`state_seq_load_file`).

### Saving the server file from the web (step 10 slice 8): built 2026-11-16 and 17 (ddaa95fc the keyed revision, then the manager's `WriteFileIf` and the route)

`PUT /api/instances/{id}/server`, body `{revision, values}`: 200 `{revision, running}`, 422 `{key, args, field}`, 409
`server-changed-elsewhere` (`fe/briefs/api-contract.md`, `crates/bff/src/server.rs`).

**The revision is keyed.** An unkeyed function of the text is an oracle on `OpencodeApiKey`, which the text holds, for
any later reader of the revision without the key (a log, a director view, a future non-administrator); FNV makes no
claim to resist an adversary ([draft-eastlake-fnv](https://datatracker.ietf.org/doc/html/draft-eastlake-fnv), section
6; its section 2.2: a secret offset basis is learnt from one known output, so a secret prefix is no MAC).

| Option for the revision | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. A keyed PRF of the whole text, the key a per-process random secret of the bff** | `siphasher` (SipHash-2-4, 128-bit key: [docs.rs](https://docs.rs/siphasher/1.0.1/siphasher/sip/struct.SipHasher.html)), 16 bytes from `getrandom` at router construction | A bff restart makes every open form stale: one 409 and a Reload. Detects every change, the key's included | **Chosen** (user, 2026-11-16) |
| B. An unkeyed hash of the text with the key's value left out | None | Misses a change of the key alone: a form opened before another administrator changed the key sends the old key back and silently reverts it | Rejected |
| C. A keyed hash with a persistent secret | A secret file the sandboxed bff must own and protect | More state for one avoided Reload per bff restart | Not now ("Revisions that do not go stale on their own" keeps it as the way if ever needed) |

SipHash is a keyed short-input PRF by design ([Aumasson, Bernstein](https://www.aumasson.jp/siphash/siphash.pdf)). The
revision is an opaque 16-hex-digit string. (The model profile and instance profile revisions are unkeyed SHA-256
since 19d: "Revisions that do not go stale on their own".)

**Where the compare-and-swap happens.** A bff-only compare leaves a window between its read and its write in which
another client's save is overwritten silently; closing it needs the compare under the manager's `writing` mutex, and
a keyed revision cannot be checked by the manager, so the two are split:

1. the bff, at the PUT, reads the file (`ReadFileAs`), computes A on that text and answers 409 when it is not the
   body's revision;
2. it then calls **`WriteFileIfAs(principal, name, contents, expected)`**, `expected` the text it just read; the
   manager, under `writing`, refuses **`Changed`** (nothing written) when the file is missing or differs byte for byte
   from `expected`, else runs `write_file`'s checks and write.

| Option for the manager side | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **`WriteFileIf` and `WriteFileIfAs`, `expected` the whole text, protocol 2** | Two methods per face, one error name, one `ManagerClient` method with a default body | None found: an old manager answers `UnknownMethod` or `BadRequest`, never an unchecked write | **Chosen** |
| An `expected` field on `WriteFileAs` | Fewer methods | An older pipe server ignores the field and writes unchecked | Rejected |
| No manager compare | Nothing | The window above | Rejected |

`WriteFileIf` takes no `keep_api_key`: its caller sent the text it read whole. The `writing` mutex orders every write,
so the compare is atomic against any manager write; a hand edit of the file as root is outside every guarantee.

**The API key in a save.** Every web read carries the key, so the body's `OpencodeApiKey` is the value to write: a
string sets it, `null` unsets it.

**The bff's steps for a PUT**, each failure answered before the next: session (401 `session-required`); body
`{revision: string, values: object}` with each value the type the read gives, else 400 `server-malformed`; values to a
`ServerConfig` (base URL through `server_cfg::normalize_base_url`, a blank `ModelsDir` or `StateDir` unset); the checks
the manager cannot run for it (`server_cfg::check`, in `pai-core`, with this machine's CPU count); render with
`server_cfg::render_for(cfg, true)`; `ReadFileAs`, the revision compare (409), `WriteFileIfAs` (409 on `Changed`), the
manager running its checks again; `Status(id)` for `running`. A failed status read after a done write is still 200
with `running: true`, so the fe says "restart to apply" (preference: the save is done, the safe hint costs at most a
needless restart).

Errors: a refusal is 422 `{key, args, field}` (`field` `args[0]` for `not-whole-number-in-range` and
`comment-markers`, `ModelsMax` for the two `load-on-startup-*` keys, `Hostname` for `bind-all-with-others`);
`AddressInUse` 422 `client-address-in-use` field `Port`, `UnresolvableHost` 422 `client-unresolvable-host` field
`Hostname`; `NotAuthorized` 403 `session-not-administrator`, the session ended; `NoInstance`, `InvalidId`,
`BadFileName` 404 `client-no-instance`; unavailable or past the manager timeout 503 `client-unavailable`; once the
write was asked, a timeout or a lost manager 504 `client-timeout`; anything else 502 `client-other`.

**ModelsDir after a save: the save creates nothing** (recommended and taken). Creating a custom path in the manager
would mean root making a folder owned by the instance's account wherever a `pai` member (or a compromised bff) names
it, `/etc` included; a custom folder is the administrator's to create with the right owner. A missing custom
`StateDir` stops the instance from starting (llama.cpp refuses a missing `--slot-save-path`). Under the manager the
node's models folder now comes from `manager.ini` ("One models folder for every engine").

**Trust boundaries.** Browser to bff: the session cookie, the same-origin guard; the revision tells the browser nothing
it was not sent. Bff to manager: the kernel's peer identity, the principal re-checked in `pai` at the call; the
manager runs every content check again, so a compromised bff can write what a `pai` member could, no more. Fails
closed: a bad body, any check, a stale revision and a missing file write nothing; an old manager refuses the new
method.

### Saving a preset from the web (step 10 items 11b, 11c, 11d, 2h): built 2026-11-17 (3eb24b2, follow-up 26f5413); the switch retired (IP4f 3a378163), the pool one `models.ini` (IP7f)

This is the design of "Saving a model profile from the web", the name the code cites: the presets became model
profiles, `presets.ini` became `models.ini`, the route was `PUT /api/profiles/model/{id}` and since NB8c (7fb95eb7) is
`PUT /api/profiles/model/{id}/document` (`crates/bff/src/model_document.rs` `save`; `parse_body` and `apply` in
`model_profiles.rs`), the error keys took the `model-profile` prefix (`model-profiles-malformed`,
`model-profile-changed-elsewhere`, `no-model-profile-named`, `model-profile-name-taken`, `model-profile-no-model`) and
the checks the `models_file` / `model_profile_section` names (`pai-core` `checks.rs`). The switch on and off
(`PUT .../enabled`, item 11b) and the switched-off file `models.ini.disabled` are retired: a model profile is on when an
instance profile's entry lists it (IP4f, IP5 0d855368), and the import joins the user's pool files into the one
`models.ini` (IP7f). The user decided (2026-11-16): the save changes only the edited lines and keeps the rest of the
file byte for byte; body `{revision, values}` with only the changed keys (a string sets, `null` removes), 200
`{revision, running}`.

**In place or the whole section.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. Edit the changed lines in place** | Two `ini::text` helpers and one pure bff function applying `values` | An edited line is rewritten whole, so an inline comment on that line goes; nothing else moves | **Chosen** |
| B. Render the whole section, as the retired configurator did | The section reader and renderer must reach the bff (about 1000 lines from `pai-app`, which the bff cannot link) | Drops comments and every key the struct does not model (a llama-server option set by hand is lost silently), rewrites spellings; breaks the user's decision | Rejected |

**(a) The revision covers the section, not the file**, `<file name> LF <section text, trailing blank lines cut>`, so a
save of another model profile in the same file gives this page no 409 (the file's text would: rejected). Built
first keyed by the bff's per-start SipHash key; since 19d-B1 (88e4d387) an unkeyed SHA-256 of the same input
(today `model_document.rs` `Files::revision`, over the record's and each form's section; "Revisions that do not go stale on their own"). The manager's compare-and-swap
still compares whole files: that guards the window between the bff's read and its write, the revision the window
between the page's read and the save (19d adds one retry on `Changed` when the section is untouched).

**What the read's `values` are**: each key as `ini::parse_sections` reads it, the value cut at the first `;` or `#`
and trimmed, the last line of a key winning, which is what llama-server reads too (its preset PEG ends a value at
`[;#]`, `common/preset.cpp` v1.0.0). An unchanged field is never sent, so a line with an inline comment stays byte for
byte; a value re-sent unchanged writes nothing; an edit to a comment alone between the read and the save is a 409.

**(b) The key-removal helper and the duplicate rule** (`pai-core` `ini::text`), both matching a key line as
`replace_key` does (any letter case, never a comment line, never a longer key such as `ctx-size-draft` for
`ctx-size`), only inside the named section:

- `remove_key(content, section, key)`: every line of that key removed, its line ending with it; every other byte kept.
- `set_key(content, section, key, value)`: exactly one line of the key remains, at the first occurrence's place. A key
  the section holds once, spelled in the exact case given, whose read value equals `value`, leaves the text byte for
  byte; a differing value, or another letter case, rewrites the line whole as `key = value` (llama-server refuses
  `CTX-SIZE`, `common/preset.cpp`, so a save must never leave it); a key occurring more than once is collapsed onto
  the first occurrence; a missing key is appended as `replace_key` does.

The bff normalizes duplicates, it does not refuse them: llama-server reads only the last line, which the page showed,
so removing the earlier ones changes nothing it reads. A section repeated in the file is not mended: the bff edits the
first, and the manager refuses the write with `model-profile-name-taken`.

**The body and what the bff refuses before the manager.** 400 `model-profiles-malformed` when the body is not
`{revision: string, values: object}` (or not `application/json`), a value is neither a string nor `null`, a set value
is empty after trimming spaces and tabs, starts or ends with another Unicode whitespace (`pai_core::ini` reads with
`str::trim`), holds a control character other than tab, or a key is not in the web-editable list (matched in exact
case). Then each set value goes through `checks::comment_markers` for every key: 422 `comment-markers` field the key.
Why a list rather than a key syntax: the manager does not check unknown keys and llama-server refuses to start on one,
so a syntax rule would let any web caller stop the next start; the list fails closed.

**Where the list lives and how a test pins it.** Two constants in `pai-core` `checks.rs`, `WEB_MODEL_PROFILE_KEYS` and
`MODEL_PROFILE_KEYS_NOT_ON_WEB`, the bff reading the first; a `pai-app` test pins that the keys `pai-app`'s
renderer writes for a full fixture equal their union and that they are disjoint, so a misspelled name, a key no
longer written and a new key nobody classified each fail it (rejected: a literal copy in the bff's own test, which is
how about 40 wrong names got into the first draft). `pai-bff` cannot link `pai-app`, hence the pin's place. The lists'
contents changed since (the placement keys left the model profile for the instance profile's entry, IP3b and IP5):
the constants are the source, not this page.

**(c) The manager checks the edited section whole.** An untouched hand-edited bad value in that section is refused
too; other sections are not checked. The 422's `field` is one rule per key in a bff table (`field_of`).

**(c1) An inline comment on an untouched line (defect found 2026-11-17; decided the same day).** `comment_markers` on
the RAW value of a text key refused every web save of a section holding `model = a.gguf ; Q8`, though the bff leaves
that line byte for byte and llama-server reads it cut at the comment.

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. `comment_markers` only on a key line no current file holds identically in the section of the same id** | The section check takes the known sections; one call in `check_contents` | A sender gets past the check only with a `(key, raw value)` pair a root/LocalSystem-owned file already holds in that very section: it cannot introduce a value with `;` or `#` | **Chosen** |
| B. `comment_markers` on the cut value | One line | Never fires: a value with `;` reaches the file and is silently shortened | Rejected |
| C. Drop the manager's check, trust the writers' own | Removes code | Breaks "the manager does not trust the bff" | Rejected |

Every other rule of the section still runs on the whole section; the bff keeps its own `comment_markers` on each set
value, and the manager's check stays the one that holds for every caller.

**(d) `running`** is true when an instance that serves the model profile (one whose instance profile's entry lists it:
"Nodes and instances" (f), `pai_core::assign`) is `active` or `activating`; a failed status read after a done write is
200 `running: true`. The edits are applied sorted by key (decided in review: `serde_json::Map` is insertion-ordered
only with `preserve_order`, which differs per build here, so appended keys would land in a build-dependent order); a
text equal to the one read is 200 with no write.

**(e) Reloading llama-server after a save: later, not now.** The router re-reads its preset file at `GET
/models?reload=1` and unloads each running model whose preset changed; it also reloads after a download finishes.
Calling it from the bff is a new boundary (bff to llama-server over HTTP, with the instance's address and API key) and
unloads a model mid-conversation: it needs its own design and a user choice (apply now or on restart), so `running`
drives "restart to apply".

**Trust boundaries.** As the server file's. A `pai` member (or a compromised bff) can write any listed key with any
one-line value, which can stop the engine's next start: the same power `pai` gives that user, no more. Fails closed: a
bad body, an unlisted key, a stale section, a changed file, any check; nothing is written.

### Nodes and instances (step 10 item 13)

Built: slices 1 to 16 and G1, G2 (2026-11-17 to 21; slice 1 ff999aae, slice 7 65bfde6a, slice 13
b5fdf9e9, slice 14 b5353049, G1 and G2 66b2bb30, slice 16 e2627082). Designed 2026-11-17, rewritten the
same day for the user's requirement change, revised the same evening for profiles (f3a519c2). Partly
superseded: the assignments (`assignments.ini`, `SetModelProfile`, the association routes) and the
global on/off switch by "Instance profiles" (the association verbs and routes retired by IP4f 3a378163,
the switch by IP5 0d855368); the instance's own `ServerProfile` key by the instance profile's (the
record now names `InstanceProfile`, `paths::instance_server_profile`); the caller-chosen instance id
and the protected `default` by "Amendment: generated ids" (UL1b, M8 860cca19); the memory check's "every
GPU of the node" by "Resources belong to the server profile" (2026-11-21). What still stands: an
instance as its section of the engine's `instances.ini`, the server profile pool, the manager's render
`models@<id>.ini`, the content and resource checks, tags, the create and remove of instances and server
profiles, the node document with the installed versions, and the node's GPU list.

**The user's decisions (2026-11-17).** The web UI's top level is the node (this machine under its host
name), its instances inside; more nodes later without redoing the page. Each instance is collapsible
and shows, collapsed, its engine, its port and its tags; tags are labels only, the router routes by
model name. Instances are added and removed from the web UI, llama.cpp first, each on its own port; a
running instance is stopped before its removal. Strata is a step of its own. Model profiles ("presets"
then) are a shared pool per node; editing one applies to every instance that serves it; one profile on
several instances is one model served several times, and the router picks a running instance. Before a
profile is applied on an instance, a resource check: the instance's `ModelsMax`, an estimate of GPU
memory, the model file present on the node, the keys accepted by the instance's engine. One node now,
without closing the way to instances on other machines (R13, step 14). The per-instance on/off
override ("Entrambi, per assignment se vuoi esplicitamente fare override") and the global switch were
built and then retired with the assignments (IP4f, IP5): an instance profile's entry list is now what
serves a model profile.

**Revision: profiles (user, 2026-11-17, step 10 item 13a).** (1) "Preset" becomes "profile"
everywhere: code, routes, error keys, CLI, strings, docs and files, with no migration (pre-release);
llama.cpp's own words (`--models-preset`, its `docs/preset.md`), the benchmark specs and bench.db's
data stay. (2) The node's menu has "Profiles" with two children, "Server" and "Model": two shared
pools. (3) The server profile holds the port and the tags, so a server profile serves one instance at a
time on a node. (4) Both kinds are per engine. Never a bare "profile" in code names, routes or keys:
always `server`/`model` with it, so Strata's "runtime profile" never collides. Second round (user,
2026-11-17): the port stays in the server profile, which is meant to be shared by instances on
DIFFERENT nodes (the director's concern, Part 2); tags are on the server profile AND on the instance,
shown as the union, the profile's first, duplicates dropped; the instance page holds state, the run
verbs, start at boot and its associations, the server form lives on the server profile's page; after a
profile save the message names the running instances that use it, with no Restart button on a profile
page. The user's three answers: server profiles keep the file name `server@<profile>.ini`; the CLI is
`pai model-profile <verb>`; a server profile created from the web starts from the defaults.

Names (the 13a rename, slice 4):

| Old | New | Where |
| --- | --- | --- |
| preset (concept, displayed) | **model profile**, "Model profile(s)" in sentence case | everywhere |
| the instance's server settings | **server profile** | everywhere |
| `presets.ini`, `presets.ini.disabled` | `models.ini`, `models.ini.disabled` (the second retired with the switch, IP5; read only by the migration) | engine dir; per user on macOS |
| `presets@<id>.ini` (render) | `models@<id>.ini` | engine dir, the manager's only |
| `server@<id>.ini` (the instance) | `server@<profile>.ini` (same format, `[Server]`) | engine dir |
| (none) | `instances.ini` | engine dir, the manager's only |
| Rust `Preset*`, `ConfigFile::Presets` | `ModelProfile*`, `ConfigFile::Models` | every crate |
| `ManagerError::NoPresets` | `NoModelProfiles`, then the keyed `instance-no-model-profiles` (slice 16) | manager, core |
| `pai preset <verb>` | `pai model-profile <verb>` | CLI |
| strings keys `preset-*` | `model-profile-*` | strings files |

`presets.ini` and `presets.ini.disabled` survive only as the per-user names an earlier install wrote,
which the import reads (`migration.rs` `USER_FILES`).

**What an instance is.** An instance is its section of its engine's `instances.ini`: id (the section),
engine (the directory that holds the record), and what it runs (since IP4, `InstanceProfile`; before
it, `ServerProfile` and its section of `assignments.ini`, which the model migration converts and then
deletes, `pai_core::migrate_model`). Options weighed for the record (2026-11-17):

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. `instances.ini` per engine dir**, one section per instance | one file the manager owns | create and remove write two files (record and render), mended at the next write or start | **Chosen**: the engine is the directory, as for both pools; the engine package ships its own `default` |
| B. A reserved key in `assignments.ini` | no new file | a key namespace shared with model profile ids | Rejected |
| C. `Instance = <id>` inside the server profile | no new file | the record spread over profiles; a switch writes two profiles and moves both revisions | Rejected |
| D. One node file `/etc/private-ai/instances.ini` with `Engine =` | ids unique by construction | the framework package would ship llama.cpp's `default` | Rejected |

`paths::instance_ids` reads `instances.ini` (valid ids only). The Windows `scm.rs` `sync` deletes
services with no record, and only from a record that reads and names at least one instance: a missing,
unreadable or empty `instances.ini` skips it and is logged, never read as "no instances" (fails
closed). Ids are unique across engines (the manager reads every engine's file; one today). Clients
read `instances.ini` with `ReadFile` and never write it (`BadFileName`).

**The server profile pool: one file per profile**, `server@<profile>.ini` (the earlier instance file,
format, `render_for`, whole-file revision, server checks and the bff's server document unchanged), over
one `servers.ini` with a section per profile (section-scoped revisions to build for nothing gained).
Profile names follow `valid_instance_id`, a safe file name. Unused profiles are allowed and serve
nothing. The launch reads the instance's server profile directly (no render: the manager owns no copy
that could drift) and `models@<id>.ini`; `LaunchError::NoConfig` names the missing profile file, or
`instances.ini` when the instance cannot name a valid profile: the launch never falls back to
`server@<id>.ini`. A profile changed while the instance runs applies at its next start (`running` in
replies).

**(a) What an instance is given: the manager renders `models@<id>.ini`.** The pool's `[*]` section
first, then every model profile the instance serves, each section copied byte for byte from the pool,
under a header saying it is generated; the launch passes it as `--models-preset`. The manager renders
under its `writing` lock after every write that changes what an instance serves, and renders every
instance again at its own start, so a write that failed halfway is mended. No client writes it
(`BadFileName`).

| Option for what an instance is given | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. The manager renders `models@<id>.ini` at each write** | one render function in `pai-core` | several files per write; a failure in between is an `Io` reply, mended at the next write or start | **Chosen**: always current, so `?reload=1` sees an edit without a restart |
| B. `run-instance` renders it at the instance's start | no render in the write path | the instance's account needs a writable place (`/etc` is not); errors only at start; a reload sees nothing new | Rejected |
| C. Each instance reads the pool directly | nothing to render | llama-server offers every section it reads: no per-instance choice | Rejected |

For the assignments themselves, one `assignments.ini` per node was chosen (2026-11-17) over a
`Presets` key in each server profile (every toggle would move the server revision, 409s on an open
Server tab) and a key in each pool section (the pool would stop being a file llama-server reads, which
macOS does directly). Superseded by the instance profiles' entry sections (IP4f 3a378163).

**(b) The checks** (each refusal writes nothing). The pool keeps its content rules (`models_file`,
`model_profile_ids_free`). The resource checks run on each instance's render: for every write the
manager renders the instances the write touches and judges, in each render, only the sections that are
new or changed against the current render, so a profile already applied is never re-judged. A refusal
names the profile and the instance (`args` `[profile, instance, ...]`).

1. **Port** (`check_address`): unique among the server profiles **in use** by instances (every engine)
   and against the bff's own address (`bff.ini`, read through `pai-core` `bff_cfg`, the service's own
   parse; an unreadable file or an invalid address holds no address, since the service does not start
   on it); two unused profiles may share a port. Run at a save of a profile in use, at a switch and at
   a create, judging the target's address against every other instance's profile and leaving out the
   switching instance's current one. Key `client-address-in-use` `[instance]` or
   `["private-ai-bff"]`. Below 1024 is not refused (Windows has no privileged ports; on Linux the
   instance fails at start); a port another program holds shows at start as `failed`: a probe at create
   is racy.
2. **One instance per server profile**: `client-server-profile-in-use` `[profile, instance]`, 409.
3. **`ModelsMax`** is the server profile's: the render's `load-on-startup` count against it
   (`load-on-startup-over-max` `[count, max, instance]`, `load-on-startup-unlimited` `[count,
   instance]`, the instance appended last; `strings::fill` ignores an argument no text names, so the
   CLI's texts keep working). Judged only when a write raises the count, or when the cap itself
   changes.
4. **Memory: the full-GPU estimate** (user, 2026-11-17: refuse anything over it, even with `fit` on or
   a CPU placement). The tensor bytes of the `model` file (every shard), less the input embedding
   tables (`token_embd`, `per_layer_token_embd`: llama.cpp keeps them in host memory whatever the
   placement), plus the KV cache for `ctx-size` tokens at `cache-type-k`/`-v` (f16 when absent); an
   absent or `0` `ctx-size` is the model's trained context, as llama.cpp reads `n_ctx = 0`
   (`common/common.h:471`, v1.0.0). The placement keys do not lower it. Refused
   `model-profile-over-memory` `[profile, instance, needed MiB, available MiB]` (needed rounded up,
   available down, no `field`) when it exceeds the GPUs' total less `GPU_RESERVE` each; which GPUs
   count is now the server profile's `Devices` ("Resources belong to the server profile"). Not
   counted: the projector, a draft model, compute buffers, other instances on the same GPUs (each
   instance alone, user 2026-11-17). Root opens the path a `pai` member wrote: a regular file only, the
   read capped at `MAX_HEADER`; the reply gives two sizes, nothing of the file. Decisions of slice 10b
   (architect, 2026-11-19, preferences unless sourced):
   - Judged where the model-file check runs, per instance in id order, on a section's effective keys
     (its own, else the render's `[*]` ones, as llama.cpp cascades, `tools/server/server-models.cpp`
     766-769, v1.0.0). Refused only when `needed > available` **and** `needed` grew against the same
     profile's estimate in today's render (found by section id; 0 when not in effect today), so a save
     of an unrelated key or a removal never fails on a profile already over (GPUs swapped, a hand edit).
     The GPUs are asked only once a section has grown.
   - The keys read: `model`, `ctx-size` (absent, `0` or not an integer: the trained context, else
     `REF_CTX`), `cache-type-k`, `cache-type-v`. The KV term is the f16 bytes per token times the
     context times the mean of the two types' sizes relative to f16, per 32 elements f32 128, f16 and
     bf16 64, f8_e4m3 32, q8_0 34, q5_1 24, q5_0 22, q4_1 20, q4_0 and iq4_nl 18
     (`ggml/src/ggml-common.h` block `static_assert`s, `ggml/src/ggml.c` type traits). A layout
     `kv_per_token` cannot read costs `FALLBACK_KV`. Only the long spellings are read.
   - Not judged: a profile with a fetch key (`FETCH_KEYS`), no `model`, or a header that cannot be read:
     the launch fails as it would.
   - The GPUs: the engine's `llama-server --list-devices` (`paths::llama_server_exe`) run **as the
     manager** (root, LocalSystem), not as the instance's account: totals are per card, and dropping to
     `private-ai` with `render video` needs supplementary groups, nightly-only in std's `CommandExt`.
     Killed after `GPU_PROBE_TIMEOUT` (30 s); cached for the manager's life keyed by the exe's path and
     mtime; a failed probe is not cached. `pai_core::proc::run_hidden_probe_within`: no stdin, each
     stream drained by its own thread keeping 4 MiB, the child killed and reaped at the bound, a 2 s
     grace for the streams after a normal exit. The exe path is resolved at the manager's start.
   - **No GPU, or no list**: the check is skipped. A CPU-only node would otherwise refuse every
     profile and a broken probe would block every save, the engine's fix included; the check guards
     memory, not a permission (the writer already holds `configure`), so skipping widens no right.
Which writes run them (the render-based checks 4 and 5): a write that changes what an instance's
render holds (an entry added or saved, a model profile saved, a `ModelsMax` lowered); a removal or a
narrowing never fails a resource check.
5. **The model file**: each file of `model` (every shard) must be a regular file; a relative `model`
   resolves against `launch::instance_current_dir`. A profile with `hf-repo`, `model-url` or
   `docker-repo` is not checked (llama.cpp downloads, `common/arg.cpp` 427-441, 480-535, v1.0.0).
   Readability by the instance's account is not checked. Only a missing file the write ADDS refuses
   (`model-profile-model-missing` `[profile, instance, path]`, `field` `model` on a save): per instance,
   the (profile, path) pairs missing from the new render minus those already missing from today's
   (slice 9, 2026-11-19), so a save of another key lands while a profile has lost its file outside the
   framework; the alternative blocks the fix of an unrelated key.
6. **Engine**: structural. A profile is its engine's file and the manager looks a name up only in the
   instance's engine directory, so another engine's profile is not found (`client-no-server-profile`,
   `no-model-profile-named`); the planned `preset-engine-mismatch` was dropped.

**(c) Tags.** `[Server] Tags = coding, fast` in the server profile, a framework key never passed to
llama-server, a `ServerConfig` field so whole-file saves keep it; and `Tags` in the instance's
`instances.ini` section (`SetInstanceTags`, `PUT /api/instances/{id}/tags`). One rule for both: 0 to
8, each 1 to 32 of `a-z`, `0-9`, `-`, no duplicates (a preference). *Decision (2026-11-20, slices 11
and 12): one tags key*, `server-bad-tags` `[reason, list, most, least chars, most chars]`, `field`
`tags`, not a second key with the same text (a string in three places for no difference a user sees).
A server save body without `Tags` is 400 `server-malformed` (no older page exists to send one, and a
refusal cannot erase tags); `[]` clears them. A `PUT .../tags` body the bff cannot read is 400
`tags-malformed`. `GET /api/instances` shows `tags`, the union, and `instanceTags`, the instance's own
for editing (never the union: saving it back must not copy the profile's tags into the instance).

**(d) The manager's methods** (pipe name = D-Bus name; every guarded one with its `As` form, under
`configure` and the `writing` lock, one action record; the current list and protocol number are in
`crates/README.md` "Through the manager"):

| Method | Signature | Refusals and effect |
| --- | --- | --- |
| `Instances()`, no authorization | `a(sssqasas)`: `(id, engine, server_profile, port, profile_tags, instance_tags)` (later fields since: `crates/README.md`) | none; in id order as `ListInstances`; port 0 and no profile tags when the profile file is missing; a section naming no profile answers `""` and the clients leave that row out |
| `ServerProfiles()`, no authorization | `a(ssqass)`: `(id, engine, port, tags, instance)`, `instance` `""` when unused | none; an unreadable file lists with port 0, no tags; never reads past `[Server]` keys, so `OpencodeApiKey` stays behind `control` |
| `SetInstanceTags(instance, tags)` | `(sas)` | `NoInstance`, `server-bad-tags`; `[]` writes the key empty |
| `CreateServerProfile(engine, profile, port)` | `(ssq)`, port `0` = absent | `unknown-engine`, `server-profile-bad-id` (`valid_instance_id`, so no name builds a path outside the engine dir), `ServerProfileExists` for any entry at the path (`symlink_metadata`: a dangling link counts); writes `render_for(ServerConfig { port, ..Default }, true)`, mode 0640 group `private-ai`; never overwrites; no address or cap check (an unused profile serves nothing) |
| `DeleteServerProfile(engine, profile)` | `(ss)` | `unknown-engine`, `NoServerProfile`, `ServerProfileInUse` (the record read with `read_record`: unreadable is `Io`, never "unused"); no special case for `default` |
| `CreateInstance` | see "Amendment: generated ids" (UL1b) and "Instance profiles" (IP4d) | the manager draws the id; slice 16's order and checks below still hold |
| `RemoveInstance(id)` | `(s)` | below |
| `Devices()`, `DevicesAs(principal)` | `-> (t, a(ssstt))` | below, "GPU distribution on the model profile page" |
| `SetModelProfile`, `SetServerProfile` | | retired by IP4f (3a378163): the instance profile's verbs replace them |

*Errors and keys* (slice 14): `ServerProfileExists(profile)` is a `ManagerError` (`client-server-profile-exists`);
`unknown-engine` and `server-profile-bad-id` are `checks::KEYS` refusals. Slice 16 made the instance
refusals keyed `Invalid` refusals rather than new variants (`instance-bad-id`, `instance-exists`,
`instance-running`, `instance-no-model-profiles`): `Refusal` already crosses both transports, so no arm
is added four times. `instance-protected` existed until M8 (860cca19) made `default` an ordinary id.

*Slice 16's decisions (2026-11-21, architect; preferences unless sourced)*, still the shape of the code:

- **`Start`, `Restart`**: after the id check and before any service call (a restart never stops what
  it cannot start again), `instance-no-model-profiles` [id] when the render holds no section but `[*]`;
  a missing render is refused too (fails closed).
- **Create**: checks in order, each writing nothing, the record read with `read_record` (`Io` on a
  failure, never "absent"); the address through the same walk as a switch (no current profile to skip).
  No `ModelsMax` check: the render loads nothing. Writes, record last: a stale section of the id from a
  hand edit removed, the render from `render_of`, then the record section appended (a newline first
  when the text does not end with one). The record write is the instance's birth: a failure before it
  leaves only a render no launch reads. **No service call**: systemd's template serves any id and a new
  id has no `wants/` link, so boot is off; Windows creates `llama.cpp_<id>` at its first `Start` or
  `SetBootEnabled` with a demand start, and `sync` at the manager's start.
- **Remove**: `InvalidId`; record read (`Io`); `NoInstance`; `Status` must be `inactive` or `failed`,
  anything else (a `Status` failure too) refused: never remove what cannot be seen stopped. Then, each
  step idempotent, record last: `ServiceControl::remove`, the render (its path from the checked id),
  the record section. A failure halfway leaves a listed, stopped instance a second remove finishes.
  Stay: the server profile, the model profiles, `state/<id>`, the Windows log, the journal. Accepted
  race: a `Start` (which does not take `writing`) between the status check and the record's removal
  leaves a running unit with no record; `Stop` needs only a valid id, and its launch fails `NoConfig`
  if it starts after.
- **`ServiceControl::remove`**: Linux `DisableUnitFiles([llama.cpp@<id>.service], false)`, `Reload`,
  then `ResetFailedUnit` with its error ignored, so a reused id does not read `failed`
  ([org.freedesktop.systemd1(5)](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html));
  the manager runs as root with no `User=`, so systemd asks polkit nothing. Windows: `gate.cancel(id)`
  first (a restart's delayed start would re-create the service), then `DeleteService`; 1060 (never
  started) and 1072 (marked for deletion) are success; a create of the same id while the service is
  marked fails at its `Start` with 1072
  ([DeleteService](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-deleteservice),
  remarks). Type-checked only.

Trust: every method crosses the boundary every write crosses (the bus or the pipe, the caller
identified by the OS, `configure` from polkit or the token, or the bff vouching for a current `pai`
member). A compromised bff can, during a member's session, create instances on free addresses, remove
stopped ones, swap what an instance runs and create or delete unused server profiles, as it can already
rewrite those files. `ServerProfiles()` exposes ports, tags and names of unused profiles to any local
caller, the class of data `Instances()` gives for used ones.

**(e) Snapshots per instance.** An unset `StateDir` is `instance_state_dir()/<id>`, `default`
included, on every OS (coordinator, 2026-11-20: pre-release, no migration of the old root folder);
every reader follows (the client restore, the CLI hints, the bff server document's
`defaults.StateDir`, `null` for an unused profile: the folder belongs to whichever instance runs it).
The instance's cwd and the model-file and memory checks keep the root (`instance_current_dir`).

**(f) The bff.** Every node-scoped route sits under the node's prefix `/api` (hub mode, Part 2, would
answer `GET /api/nodes` with `api` = `/api/nodes/<node>`); at `/api` in every mode: `version`,
`session`, `node`, `nodes`. Every route is behind an administrator's session (401
`session-required`, the manager not asked), `NotAuthorized` on an `As` call is 403
`session-not-administrator` ending the session, a `NotAuthorized` on the bff's OWN call (`Instances()`,
`Status`) is 502 `client-not-authorized` with the session kept; no manager, or a write past
`write_timeout`, 503 `client-unavailable` (a retried create then answers 409, a retried delete 404);
anything else 502 `client-other`. The routes this record added and that stand (the full list:
`crates/bff/README.md`):

| Route | Body / reply | Errors |
| --- | --- | --- |
| `GET /api/profiles/server` | `[{id, engine, port, tags, instance}]` sorted by id, read as the bff's own account | 401, 503, 502 |
| `GET`/`PUT /api/profiles/server/{id}` | the server document (`values`, `revision`, `defaults`, `limits`, `interfaces`, `withheld`, `instance`); 200 `{revision, running, instance}` | 404 `client-no-server-profile` `[id]`, 409 `server-changed-elsewhere`, 400 `server-malformed`, check keys 422 |
| `POST /api/profiles/server` `{"engine", "id", "port"?}` | 201 `{id}` | 400 `server-profile-malformed` (a non-integer port too), 422 `unknown-engine`, `server-profile-bad-id`, `not-whole-number-in-range` with their `field`, 409 `client-server-profile-exists` |
| `DELETE /api/profiles/server/{id}` | 204 | 404 `client-no-server-profile`, 409 `client-server-profile-in-use` `[profile, instance]` |
| `GET /api/instances` | items `{id, engine, state, port, tags, instanceTags, boot, removable, ...}` | a `NoInstance` status drops that item; any other failed read fails the list |
| `PUT /api/instances/{id}/tags` `{"tags"}` | 204 | 404 `client-no-instance`, 422 `server-bad-tags`, 400 `tags-malformed` |
| `POST /api/instances`, `DELETE /api/instances/{id}` | 201, 204 | the refusals above with their `field`; 502 `client-service-failed` with the message kept out of the body |
| `POST .../start`, `.../restart` | | 409 `instance-no-model-profiles` [id] |

The document's `instance` is the instance using the profile; its failure to read is its error, never
`null`, which would offer Delete. Delete is offered only while `instance` is `null`, and the manager
still refuses one in use, since the page may be stale. `boot` is `BootEnabled(id)`, `null` when that one
read fails, never failing the list. Retired: `/api/presets*`, the instance's model profile association
routes and `PUT /api/profiles/model/{id}/enabled` (IP4f, IP5), and `GET`/`PUT /api/instances/{id}/server`
is kept beside the profile route. Answers to the web UI's first round that still bind: (3) the list
carries `removable`; (5) a never-started instance is `inactive` on both OSes; (10) a port below 1024 is
not refused; (11) a new instance serves what its instance profile lists, nothing by default.

Renamed error keys (13a, args unchanged unless said): `preset-name-taken` -> `model-profile-name-taken`;
`preset-no-model` -> `model-profile-no-model`; `invalid-preset-id` -> `invalid-model-profile-id`;
`no-preset-named` -> `no-model-profile-named`; `preset-changed-elsewhere` ->
`model-profile-changed-elsewhere`; `presets-malformed` -> `model-profiles-malformed`;
`preset-over-memory` -> `model-profile-over-memory`; `preset-model-missing` ->
`model-profile-model-missing`; `client-no-presets` -> `client-no-model-profiles`, later the keyed
`instance-no-model-profiles`; `preset-engine-mismatch` dropped. New: `client-no-server-profile` `[id]`,
`client-server-profile-in-use` `[profile, instance]`, `client-server-profile-exists` `[id]`,
`server-profile-bad-id` `[id]`. Grep safety: the strings keys `profiler-attach*` share the letters
`server-profile`; every new key has a hyphen right after `profile`, so grep `server-profile-` with the
hyphen, never the bare word.

*Slice 13's decisions (2026-11-20, architect; preferences unless sourced).* They carry two user
requirements of 2026-11-19: the About place (every installed version) and a navigation of hosts holding
their instances.

- **Every client that needs an instance's server file asks the manager which profile it names** and
  reads that file: `pai-app` `ServerControl`, the import's target, the bff's server document. Failures
  are closed: an id not listed is `NoInstance` (404 `client-no-instance`), a failed call is its error,
  never a fall back to `server@<id>.ini`, which would read or write a file the instance does not use.
  The rule lives on as `paths::instance_server_profile`.
- **The installed versions are files the packages ship**, read by the bff. Each engine package and each
  GPU runtime package installs `versions/<package>` holding its own version: Linux
  `/usr/share/private-ai/llama.cpp/versions/{llama.cpp,llama.cpp-rocm,llama.cpp-cuda,llama.cpp-vulkan}`,
  each owned by its own package (`components::of`); Windows `<InstallDir>\share\versions\` in
  llama.cpp's MSI (`paths::engine_install_dir`), `llama.cpp` with the MSI's version and one file per
  bundled runtime with `components::dist_version` of its dist. macOS: none (no bff). The framework's
  version is the bff's own (`CARGO_PKG_VERSION`): the packages pin the framework to one version.

  | Option for reading the versions | Cost | Risk | Verdict |
  | --- | --- | --- | --- |
  | **A. One version file per package, the bff reads the directory** | xtask writes the files, one `of` rule, a pure reader in `pai-core` | a file says only what our build shipped; packages built before it show no engine until reinstalled | **Chosen**: one mechanism on both OSes, no process spawned |
  | B. The package database (`dpkg-query`, `rpm -q`), registry values on Windows | no Linux packaging change | two mechanisms; this machine has both `rpm` and dpkg, so which owns the install is a guess; a process per request | Rejected |
  | C. The manager reads, behind an unauthenticated `Versions()` | ready for remote nodes | a protocol method for public data the bff can read itself (`/usr/share` stays readable under `ProtectSystem=strict`, systemd.exec(5); `Program Files` and `HKLM\Software` are readable by Users) | Waits for step 14: the reader is in `pai-core`, a remote node's manager wraps it then |

  The reader (`pai_core::versions::installed(dir)`): every regular file named `llama.cpp` or
  `llama.cpp-<a-z0-9>+`, at most 128 bytes, its first line trimmed, printable ASCII, else skipped;
  the engine is listed only when its own file is there, its backends are the other files sorted. Read
  at each request. Trust: the directory is root's (Windows: the MSI's), the trust of the binaries
  beside it; the reply is public package data, shown only to a session.
- **`GET /api/node`** (behind a session, asks the manager nothing for these fields):
  `{"name": "<host name>", "api": "/api", "version": "2.99.1", "engines": [{"engine": "llama.cpp",
  "version": "1:1.1.0+pai4", "backends": [{"name": "rocm", "version": "10.1.0"}, ...]}]}`. `name` is
  `listen::hostname()`, `localhost` when empty; `engines` `[]` when none is found. The node's own
  facts from the manager joined it later ("About and node info").

*GPU distribution on the model profile page (`PLAN.md` item 13, fe brief 02 row 2f; architect,
2026-11-20; preferences unless sourced).* The web edits a model profile's `device`, `split-mode` and
`tensor-split` (since IP3b these keys live in the instance profile's per-model entry, the rules below
unchanged).

1. **Where the device list comes from: `Devices()` and `DevicesAs(principal)`.** (a) The bff probes
   itself: rejected; it runs no engine, the system user `private-ai-bff` is in neither `render` nor
   `video`, and adding it would give the network-facing process GPU device access to read one list;
   across machines the devices are the node's. (b) A manager read with no authorization: rejected, any
   local account could make root spawn the engine on every call while the probe fails. (c)
   **Chosen**: `Devices()` under `control` (the quiet check, as `Status`) and `DevicesAs` as every `As`
   method; a refused call runs no probe; not recorded, not under `writing`.
   - The probe is the memory check's, widened not doubled: the cache holds the parsed devices and the
     probe's time. Probes are serialized (a mutex held across the run), so no caller can have more than
     one engine child running, and a reader that waited takes the answer of the probe it waited for,
     failure included. The args are fixed and the exe is `paths::llama_server_exe()`: nothing from a
     caller reaches the command line. A probe that parsed only the CPU line is answered but not cached
     (a GPU backend that failed once is read again); a partial failure (ROCm down, Vulkan up) caches
     until the exe changes or the manager restarts: accepted.
   - An entry: `id` (the token `device` takes, `ROCm0`, matched case-insensitively by llama.cpp,
     `ggml_backend_dev_by_name`), `name`, `backend` (the id without its trailing digits), `total_mib`,
     `free_mib` (free AT THE PROBE, shown with `probed_at`, never as now). Every device but the CPU
     pseudo-device (llama.cpp refuses CPU in `device`, `common/arg.cpp` `parse_device_list`), in probe
     order, duplicate views of one card included. Caveat: the instance runs as `private-ai`, which could
     see fewer devices than root; untested.
   - Wire: D-Bus `Devices() -> (t, a(ssstt))`, `probed_at` Unix seconds (0 = no probe answered), then
     `(id, name, backend, total_mib, free_mib)`; pipe `{"probed_at", "devices": [...]}`. zbus sets no
     method timeout unless asked (zbus 5.19.0, `connection/builder.rs`, `method_timeout: None`); if a
     transport cuts a cold call, the probe still finishes and caches.
2. **`GET /api/node/devices`**: a page read (moves the idle deadline, fetched once, never polled),
   `DevicesAs` as the signed-in user, 503 past `DEVICES_TIMEOUT` (`GPU_PROBE_TIMEOUT` plus 5 s). No probe
   answer is 200 `{"probedAt": null, "devices": []}`, a CPU-only node `devices: []` with a time: never an
   error page. Ids a profile names that the list lacks are the web UI's to show.
3. **The save path.** `device`, `split-mode` and `tensor-split` are web keys, carried as strings. Two
   rules in `model_profile_section`:
   - `device_list(key, value)` for `device`, `device-draft`, `mmproj-device`: split on `,`, every entry
     non-empty with no whitespace (llama.cpp does not trim: `ROCm0, ROCm1` is `invalid device:  ROCm1`),
     no `=`, not `CPU` in any case, `none` only alone. Key `device-bad-name` `[key, entry]`.
   - `tensor_split(value)`: split as llama.cpp does, a run of `,`/`/` one separator and a trailing one
     ending the list (`common/arg.cpp` `-ts`, regex `[,/]+`,
     [re.tokiter.incr](https://eel.is/c++draft/re.tokiter.incr)), so `3,,1` and `3,1,` are taken, `,3`
     refused; at most 15 entries (llama.cpp throws at 16); each a finite number `>= 0` (negative, `inf`,
     `nan`, `3x` refused as nonsense, a preference). Key `tensor-split-format` `[value]`.
   - **The device rule judges the value llama.cpp reads** (As built ruling at the G1 review, 2026-11-21): the
     preset reader (`common/preset.cpp` `parse_ini_from_file`, v1.0.0) cuts at the first `;`/`#` and
     trims, which is `RawSection::get`; so `device = ROCm0 ; note` is taken. A body value with `;`/`#`
     is already 422 `comment-markers` at the bff.
   - **Not judged against the probed list**: a card can vanish for a while (the ROCm runtime missing
     turns ROCm0 into Vulkan only), and since the rules run on a whole changed section, that would block
     saving any other key of every profile naming it. The probe also runs as root, not as the instance.
     A well-formed unknown id saves; the web UI flags it. Superseded in part since: a device outside
     the server profile's `Devices` is refused (`model-profile-device-outside`, user 2026-11-21,
     "Resources belong to the server profile").
   - Decided by the user (2026-11-20): no refresh, the page shows each card's free memory as of
     `probedAt` (live memory came later: "Live GPU memory on the node page").

*Packaging.* llama.cpp's packages (deb, rpm, MSI) ship `models.ini` (empty), `server@default.ini` and
`instances.ini` (`[default]`), copied only when missing (since IP8, `server@default.ini` and
`instance-profiles.ini` only while `instances.ini` is missing: `installer/AGENTS.md`). The framework's
`.deb` and `.rpm` require the engine's build revision that ships the record; the framework MSI's
`LlamaCppMin` can name only the release, because Windows Installer compares three version fields
([ProductVersion](https://learn.microsoft.com/en-us/windows/win32/msi/productversion)). An engine MSI
of the same release without the record therefore installs beside it: the manager keeps the services,
lists no instance and logs it, and the launch refuses naming `instances.ini`, until the engine MSI is
installed again or the next release raises the minimum. Windows reads the files in
`%ProgramData%\llama.cpp\config\` through that folder's ACL (all services read, `S-1-5-80-0`). macOS
(`Direct`): per-user `models.ini` and `server.ini`, no instances.

*The CLI.* `pai` acts on the instance `--instance` names (else the only one, else `default`), its
server profile the one the manager names; macOS keeps its per-user files.

**(h) The router and other nodes.** The router sends a request for model `m` to a running instance of
the node whose render serves `[m]`. What an instance serves always names model profiles of its own
node's pool and is checked by that node's manager, where the GPUs and files are; serving a profile on
another machine is, with the director, writing it into that node's pool and listing it there. Keeping
one profile equal across pools is step 14's to design; nothing here assumes one node.

**Slices** 1 to 16, G1 and G2 are built (see the first paragraph); the web UI's instance and profile
pages came with the fe slices of step 10 item 13 and were reworked by "Instance profiles" (IP6).

### Monitoring and log consultation (step 10 item 13d): accepted (user, 2026-11-21), approach (a); superseded in its mechanism by "LV: the log screen, read by a small observer service" (user, 2026-12-11)

The requirement (user, 2026-11-21, `PLAN.md` step 10 item 13d): the native GUI's HW Monitor streamed
to the web UI, a history chart of the same metrics, and a module that collects the metrics and routes
an administrator's log reads to the host that holds the log; logs stay on each host, read on demand,
no central collector yet. External tools welcome where they fit (OpenTelemetry named).

**What stands of this record.** The user chose (a), our own sampler and tiered store with an export
later, on 2026-11-21. On 2026-12-11 the user moved both halves out of the manager into the
always-running observer `pai-manager observer` ("LV: the log screen, read by a small observer
service" and its "Always running, and the node's metrics"): the logs are read there (no `ReadLog`
manager verb), and the sampler and the history store are built there (M1 5d94f2c7 to M5 1543d5c3,
`pai_core::node_sample`, the store under the observer's `StateDirectory=`), polled by the bff (no SSE
stream). The planned `pai-hwmon` crate was not made (three small readers in `pai-core` instead);
`pai-app`'s `hwmon` stays the GUI-era sampler. What still binds from here: the comparison of external
tools below (why none was taken), the history tiers, who may read logs, and the direction for a
central collector.

**What GPU monitoring needs, and who gives it** (the GUI's bars are the bar to meet):

| Source | amdgpu busy | VRAM | GTT / shared | memory activity | NVIDIA | Windows |
| --- | --- | --- | --- | --- | --- | --- |
| Our `hwmon` | yes | yes | yes | yes | NVML: busy, VRAM, memory activity, PCIe | PDH + D3DKMT, every adapter |
| OTel Collector `hostmetrics` | no GPU scraper ([README](https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/main/receiver/hostmetricsreceiver/README.md)) | | | | | |
| OTel `windowsperfcounters` | | | | | | any PDH counter, so `GPU Engine` and `GPU Adapter Memory` by configuration; contrib only, beta ([README](https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/main/receiver/windowsperfcountersreceiver/README.md)) |
| node_exporter `drm` (off by default, amdgpu only) | yes | yes | yes | no | no (points to DCGM) | ([README](https://github.com/prometheus/node_exporter), [drm_linux.go](https://github.com/prometheus/node_exporter/blob/master/collector/drm_linux.go)) |
| windows_exporter `gpu` (off by default) | | | | | | engine time, dedicated, shared ([collector.gpu.md](https://github.com/prometheus-community/windows_exporter/blob/master/docs/collector.gpu.md)) |
| DCGM exporter | | | | | Linux only; GeForce "limited functionality" ([DCGM getting started](https://docs.nvidia.com/datacenter/dcgm/latest/user-guide/getting-started.html)) | no |
| AMD device-metrics-exporter | Instinct MI2xx/MI3xx, MI350P, "Radeon AI platform"; Ubuntu 22.04/24.04, in a container ([docs](https://instinct.docs.amd.com/projects/device-metrics-exporter/en/latest/)) | | | | | no |
| Telegraf `amd_rocm_smi` | yes | yes | not listed | yes | `nvidia_smi` input | needs the `rocm-smi` binary ([README](https://github.com/influxdata/telegraf/blob/master/plugins/inputs/amd_rocm_smi/README.md)) |
| Netdata `proc.plugin` amdgpu | yes | yes | yes | yes | `nvidia_smi` module | ([AMD GPU](https://learn.netdata.cloud/docs/data-collection/hardware-devices-and-sensors/amd-gpu)) |

No external tool covers the GUI's set on both systems alone: every external option needs at least
two agents per node (a host one and a GPU one, on Linux a different GPU one per vendor), and on Linux
NVIDIA's own exporter is the data-centre one.

#### Options (licences and versions from each project's GitHub record, 2026-11-21)

- **(a) Our own sampler, a small fixed-size history store, read through the bff** (chosen). No new
  process, account, port or bundled Go binary per node; covers every bar the GUI has; one trust path
  (session, `As`-style principal, the `pai` check) for metrics and logs; rides step 14's mTLS link with
  no second trust fabric. Readings named and united so a later export (OTLP, or a Prometheus text
  endpoint) is a mapping, not a redesign.
- **(b) OpenTelemetry.** (b1) The Rust SDK (`opentelemetry-0.33.1`, Apache-2.0; metrics and the OTLP
  exporter stable, logs stable as a bridge, [README](https://github.com/open-telemetry/opentelemetry-rust))
  only emits: no live view, no history; kept as the later export of (a). (b2) The Collector per node:
  `hostmetrics` has no GPU scraper; `journald` is alpha, Linux only, shells out to `journalctl` and needs
  its user in `systemd-journal` ([README](https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/main/receiver/journaldreceiver/README.md));
  the contrib build that has it is 97 to 109 MiB ([releases](https://github.com/open-telemetry/opentelemetry-collector-releases/releases)),
  plus a store (Prometheus 3.16.0, [storage](https://prometheus.io/docs/prometheus/latest/storage/), or
  VictoriaMetrics). Rejected: a new account and listeners per node, logs pushed continuously (the
  opposite of read on demand), a second trust fabric beside the manager's.
- **(c) Prometheus exporters and a TSDB** (node_exporter 1.13.1, windows_exporter 0.32.1,
  dcgm-exporter 4.9.0, [README](https://github.com/prometheus-community/windows_exporter)). Rejected:
  three to four HTTP listeners and packages per node, no memory activity or NVIDIA PCIe on consumer
  cards on Linux, no logs, again a second trust fabric for step 14.
- **(d) Other agents**: Telegraf 1.40.3 (MIT, shells out to `rocm-smi`/`nvidia-smi`), Vector 0.62.0
  (MPL-2.0, a pipeline not a store), Netdata 2.13.0 (GPL-3.0, its own dashboard and access model;
  "under 5% of one CPU core and about 200 MB of RAM",
  [resource utilization](https://learn.netdata.cloud/docs/netdata-agent/resource-utilization); a GPLv3
  program can be bundled with the AGPL-3.0-or-later packages under section 13 of both licences,
  https://www.gnu.org/licenses/agpl-3.0.html, https://www.gnu.org/licenses/gpl-3.0.html). Each fits an
  operator who already runs it; none removes the on-demand log read through the `pai` check.

**Who may do what** (user, 2026-11-21). Metrics: hardware load is no secret (the GUI shows it to any
desktop user). Logs: an administrator (a `pai` member) on the web; this widens Linux journal access
from root and `systemd-journal`/`adm`/`wheel` to `pai` for the instance units only: every `pai` member
reads instance logs. Logs may hold request details (whether llama-server writes prompt text at its
default verbosity is unverified), which is part of why the read is admin-only. The fail-closed rules of
the read (an id not in `instances.ini` refused before anything runs, an argument vector with no shell,
bounded output) are the observer's now: "LV".

**History: RRD-style tiers** (user, 2026-11-21: the resolution follows the range, about the same
number of points per chart, configurable). History is a fixed set of tiers, each a step and a
retention, so a fixed number of buckets used as a ring (slot = time / step modulo the count); each
bucket holds, per series, min, average, max and the count of samples (0 is a gap, drawn as one). The
first tier folds the 1 s samples; each next tier folds whole buckets of the one before (min of mins,
max of maxes, the average weighted by count), which is exact only when each step is a whole multiple of
the previous one. The tiers, 720 points at each tier's full range:

| Tier | Step | Retention | Buckets |
| --- | --- | --- | --- |
| 1 | 5 s | 1 h | 720 |
| 2 | 20 s | 4 h | 720 |
| 3 | 2 min | 24 h | 720 |
| 4 | 15 min | 7 days | 672 |
| 5 | 1 h | 30 days | 720 |

(15 minutes, not the 14 that 720 points would give, so the 1 h step stays a whole multiple.) A range
reads the finest tier whose retention reaches back to its start. The tiers are fixed in code
(`pai_core::node_sample::TIERS`); the `[Metrics] Tiers` key of `manager.ini` designed here (1 to 8
tiers, steps ascending and each a whole multiple of the previous, retentions whole multiples of their
step, 2 to 10 000 buckets, a bad value logged and the defaults kept, a changed tier starting empty)
waits until asked. The store is SQLite, one table per tier keyed by slot, overwritten in place so the
file does not grow, writes batched (preference over a file of our own written at offsets, for SQLite's
atomic commit).

**Open after this design:** an export (OTLP through b1, or a Prometheus endpoint, the observer's second
socket in "Metrics in the observer") when a central store is wanted; the manager's own action log in
the log view; a per-instance GPU attribution; 13d's further series (GPU busy, GTT, memory activity,
swap, disk, NVML).

#### A future central log collector (not built)

Asked by the user on 2026-11-21 so that today's choice does not block it; the direction, judged now,
built later (with or after Part 2).

| Piece | Choice | Source |
| --- | --- | --- |
| Common format | OTLP logs | VictoriaLogs ingests OpenTelemetry, Loki JSON, Elasticsearch bulk, journald export format and others ([data ingestion](https://docs.victoriametrics.com/victorialogs/data-ingestion/)) |
| Node agent, recommended | **Fluent Bit** v5.2.0, C, Apache-2.0 (GitHub record); Linux, macOS, Windows ([supported platforms](https://docs.fluentbit.io/manual/installation/supported-platforms)); `systemd` input reading the journal through libsystemd with a `_SYSTEMD_UNIT` filter and a cursor kept in its `DB` ([systemd input](https://docs.fluentbit.io/manual/pipeline/inputs/systemd)), `tail` for the Windows log files; OTLP out over HTTP (protobuf) or gRPC with `tls.crt_file`/`tls.key_file`/`tls.ca_file` ([OpenTelemetry output](https://docs.fluentbit.io/manual/pipeline/outputs/opentelemetry)) | as cited |
| Node agent, alternative | The OpenTelemetry Collector: one agent for metrics and logs only if metrics went OTel (option b), but its `journald` receiver is alpha, Linux only and shells out to `journalctl` (above), and contrib is 97 to 109 MiB | as cited |
| Central store | **VictoriaLogs** v1.54.0 single node, Apache-2.0 (GitHub record), 12 MiB `linux-amd64` archive, on the director's node; 7 days retention by default (`-retentionPeriod`), an optional disk cap; TLS and basic auth in the open binaries, **mTLS only in Enterprise** ([security](https://docs.victoriametrics.com/victorialogs/security-and-lb/), [flags](https://docs.victoriametrics.com/victorialogs/)) | as cited |
| Not chosen | Promtail: end of life on 2026-03-02, development moved to Grafana Alloy ([Promtail](https://grafana.com/docs/loki/latest/send-data/promtail/)). Loki: **AGPL-3.0** (GitHub record of `grafana/loki`, so the user's belief is confirmed), with Alloy (Apache-2.0) only if Grafana dashboards are wanted. Vector (MPL-2.0): valid, no gain over Fluent Bit here | as cited |

The trust boundary is the part to design then, not the tools: open VictoriaLogs cannot check a
client certificate, so it listens on the director's loopback only and the nodes reach it through an
ingest endpoint of the director that checks each node's pinned key (Part 2's identity, no second
fabric); the agent on each node is one more account reading the journal (read only, in
`systemd-journal`). Logs then leave the node continuously, a change from "read on demand" the user
approves when that step comes; the on-demand read stays for a node with no collector. What it asks of
today's design: the logs stay in their native form, and the observer's Linux cursor is the journal's
own, so the web view and a collector speak of the same positions.

### Resources belong to the server profile (step 10 item 13, "placement follows"): accepted (user, 2026-11-21); built (R1 a1a3458e to R5 abb9868f); its model profile placement keys superseded by "Instance profiles" (placement and memory per model, 2026-11-26)

**Decided by the user (2026-11-21)**, each the recommendation of (6) below: (1) option (a) of (3):
the GPUs in the server profile (`[Server] Devices` -> `--device`), the split weights and optional fixed
values (`n-gpu-layers`, `n-cpu-moe`, `fit-target`) beside the model, `--fit` places the rest; (2) a GPU
is named by the probe's id (`ROCm0`), the bus id later only if ordinals move; (3) the memory check
counts only the GPUs of the instance's server profile (every GPU when `Devices` is unset): this
**replaces** the 2026-11-17 rule, confirmed 2026-11-20, that every instance is checked against every
GPU of the node; (4) RAM is shown in the inventory, with no budget and no OS limit.

The user's words (2026-11-21, translated): "A bare model profile cannot know the GPU/CPU distribution
until it is applied to an instance. There is a server profile that associates the resources to use with
the profile, so a profile associated with that hardware has those resources. Maybe we also need to
profile the available hardware: GPU VRAM, RAM, GPU, CPU and the SDKs used?"

Slices R1 to R5 are built as designed; As built, RAM and threads are read in `pai_core::host` (not the
planned `pai-hwmon`). What changed since: the placement keys this record left in the model profile moved, with the memory
keys, to the instance profile's per-model entry (`checks::PLACEMENT_KEYS`; "Instance profiles", the
placement and memory amendment, IP3b; the page cards left the model profile page with IP5 0d855368).
`Devices` stays the server profile's; how it meets an entry's `device` is "DV".

**Facts the design rests on** (llama.cpp v1.0.0, `build/linux/llama.cpp`, read 2026-11-21):

1. *The router's own argv wins over every model profile.* `load_models` cascades `[*]` into each section,
   then overlays the router's command-line options on every model's preset (`preset.merge(base_preset)`,
   `tools/server/server-models.cpp` 791-795; `common_preset::merge` overwrites, `common/preset.cpp` 136).
   Only the reserved options are dropped first (`unset_reserved_args`, 285-302: models dir, max, margin,
   preset, keys, TLS, connect; not `device`, `threads`, `tensor-split`). So a flag the server profile
   puts on the router's argv is the value of that option in every child, whatever a model profile says.
2. *`--device` is parsed by the router at its start*: `parse_device_list` loads the backends and throws
   `invalid device` for an unknown or CPU name (`common/arg.cpp` 1127-1145, option at 2701, env
   `LLAMA_ARG_DEVICE`); so an instance given a vanished device does not start (fails closed, the journal
   or the instance log says why).
3. *`--fit` is on by default* and "adjusts unset arguments to fit in device memory" (`common/arg.cpp`
   2852, `common/common.h` 497), with a per-device margin `--fit-target` (default 1024 MiB each,
   `common.h` 502). With `n-gpu-layers` and `tensor-split` left unset, llama.cpp itself derives the
   placement over the devices it is given.
4. *`tensor-split` is positional over the device list*: the first `n_devices` weights are used, the rest
   ignored; all zero means an even split (`src/llama-model.cpp` 1746-1765). A weight list written for
   two cards stays valid on one or three.
5. *`--list-devices` prints name, description and memory only* (`common/arg.cpp` 1149-1172). The PCI bus
   id exists in the device properties (`ggml_backend_dev_props.device_id`, set by the CUDA/HIP and
   Vulkan backends: `ggml/include/ggml-backend.h` 178-181, `ggml-cuda.cu` 6159, `ggml-vulkan.cpp` 15878)
   but is not printed: two identical cards (the user's two R9700) are told apart only by ordinal.
6. *No llama-server flag caps host memory* (none in `common/arg.cpp`); a RAM limit is an OS mechanism:
   systemd's `MemoryMax=` (systemd.resource-control(5),
   https://www.freedesktop.org/software/systemd/man/latest/systemd.resource-control.html) or a Windows
   job object's `JobMemoryLimit` (https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_extended_limit_information),
   both of which kill or fail allocations rather than plan placement.

#### (1) The node inventory

The node's GPUs (`id` as `device` takes it, `name`, `backend`, `totalMib`, `freeMib` at `probedAt`),
`ramMib` (total physical memory) and `cpuThreads` (`std::thread::available_parallelism`,
https://doc.rust-lang.org/std/thread/fn.available_parallelism.html) come from the manager's
`Devices()` / `DevicesAs()` (D-Bus `(ta(ssstt)tu)`, pipe `ram_mib`, `cpu_threads`; RAM and threads read
in `pai_core::host`, answered whatever the probe did), served as `GET /api/node/devices`. The manager,
not the bff: across machines only the node's manager sees its hardware, and the bff's
`PrivateDevices=yes` hides the GPUs anyway. The backends the engine can load are the distinct `backend`
values of the GPU rows. The server documents' `limits.Threads` stay on the bff's own count (`Devices()`
runs the probe, up to 30 s, which the 5 s document read cannot carry); a `Threads` above `cpuThreads`
stays legal (llama.cpp takes it).

**Stable identity.** (i) the ggml name (`ROCm0`), as the probe and `device` already use: free, but an
ordinal can move when a runtime is missing or a card is added; (ii) the PCI bus id, which needs a
llama.cpp patch printing `device_id` in `--list-devices` (fact 5) and a resolve step at every launch
(`run-instance` execs llama-server and cannot ask the manager's probe). Chosen: (i) now, shown with the
card's name and size; (ii) when a moved ordinal is seen on a real node; fact 2 makes (i) fail closed.
Step 14: the director reads each node's inventory through the same method; a server profile names
devices of its own node only, so nothing crosses nodes.

#### (2) The server profile's resource set

| Key in `[Server]` | Values | Maps to | Absent |
| --- | --- | --- | --- |
| `Devices` | an ordered list of probe ids (`ROCm0,ROCm1`), or `none` (CPU only) | the router's `--device` (fact 1: wins over every model's `device`) | no flag: every GPU of the node |
| `Threads`, `ThreadsBatch` | counts | `-t`, `--threads-batch` | llama.cpp's default |
| `ModelsMemoryMargin` | MiB per device | `--models-memory-margin` | 0 |
| RAM budget | not now (decision 4) | | |
| Backend | not a key: the backend is in each id | | |

`Devices` is judged by shape only (`checks::device_list`: no spaces, no CPU, `none` alone; keyed
`device-bad-name` `[Devices, entry]`), never against the probe (a card can vanish for a while and must
not block saving other keys); the web UI flags an id the inventory lacks, and the instance then does
not start (fact 2). Mixed backends (`ROCm0,Vulkan1`) are a warning in the UI. Written under
`configure` as every server key, as a `ServerConfig` field (a save renders the whole file); it reaches
llama-server as argv entries (`Command::arg`, no shell), so the rule is about llama.cpp's parse, not
injection.

#### (3) Where placement lives

| Option | Cost | Risk |
| --- | --- | --- |
| **(a) Intent beside the model, devices in the server profile, placement by llama.cpp** (chosen) | one key and one flag; positional weights over `Devices` (fact 4), optional pins, `--fit` derives the rest (fact 3) | pins tuned for two cards kept on one card fail at load; the cure is a second profile for that hardware |
| (b) Per-assignment overrides (the `assignments.ini` of then, retired by IP4f 3a378163) | a value grammar, a render that edits sections, new routes | the most precise; the tuning becomes per pair, which the pool was meant to avoid |
| (c) Placement keys in the server profile | the keys on the router's argv | one `n-cpu-moe` or `tensor-split` for every model of an instance: wrong for all but one |

(b)'s need, placement per (instance, model), was later met by the instance profile's per-model entry
("Instance profiles", 2026-11-26), which holds the placement and memory keys.

**The memory estimate per pair.** `needed` is the full-GPU estimate of the model as the instance
renders it; `available` the sum, over the cards the instance's server profile names in `Devices`, of
total less `GPU_RESERVE` (one card seen by two backends counted once, as `gpu_pool`;
`pai_core::devices::devices_usable`); `Devices` absent: every card; `none`, or no named id in the
probe: skipped. Judged by `check_render_memory`, one of `pair_fit`'s checks in the render pass (IP3c
c058302e), at the manager's start and after the writes that re-render; a write that narrows the cards
(a server profile switch, a save of an in-use server profile narrowing `Devices`) judges a need that
fit the old cards and not the new ones, never re-judging what was already over. A profile that does
not fit keeps the instance's last good pair and reports it not converged with
`model-profile-over-memory` `[profile, instance, needed, available]` ("Convergence"). Pinned by
`manager_pair_memory_check_e2e`.

**Security.** No new boundary: the inventory rides `Devices`/`DevicesAs` (the quiet `control` check,
the `As` gate for the bff); `Devices` is written under `configure`. Naming a device in a server profile
adds only that it applies to every model of the instance. A wrong id fails the instance's start, never
the manager. The RAM and CPU counts are given only to callers the gate admits.

Later, each when asked: the bus-id patch ((1) option ii), a RAM budget (decision 4), CPU pinning
between instances (`--cpu-mask`, `common/arg.cpp` 1508), the GUI's `Devices` field.

#### (6) Decisions for the user (answered 2026-11-21, the recommendation to each)

1. **Where placement lives**: (a); or (b) per-assignment overrides; or (c) all placement keys in the
   server profile.
2. **How a server profile names a GPU**: the probe's name now, the bus id later if ordinals move; or
   the PCI bus id now (a llama.cpp patch and a resolve step at launch).
3. **The memory check counts**: only the GPUs of the instance's server profile; or every GPU of the
   node, as decided on 2026-11-17.
4. **RAM**: shown in the inventory, no budget yet; or a budget the check reads; or a limit the OS
   enforces (`MemoryMax=`, a job object).

### Layers, MoE and tensor placement on the web model profile page (step 10, 2g and 2j): accepted (user, 2026-11-21); built (L1 49f12ede, L2 e1de6be0, L3 and L4 4cfa9098, 2g d2dc0567, J1 65705579, 2j TP1); the cards moved to the instance profile's per-model entry (IP5 0d855368, IP6)

**Decided by the user (2026-11-21)**, see (5): 1. the sliders read the saved `model`; 2. an `hf-repo` not
yet downloaded gives no layer facts; 3. **not** the recommendation: the manager **refuses** a profile
whose `override-tensor`, `device-draft` or `mmproj-device` names a GPU outside its instance's server
profile `Devices` ("The device bound" below); 4. `moe-cache-mib` later, with its floor. Since brief 95
it is editable on the instance profile's entry page, its floor still not judged there ((2)).

What stands: the manager's model read (`ModelInfoAs`, served at
`GET /api/profiles/model/{id}/model-info`), the value rules, and the device bound. The sliders and the
tensor table edit keys that now live in the instance profile's per-model entry (`checks::PLACEMENT_KEYS`),
on its page since IP6; the model profile page keeps only `checks::MODEL_PROFILE_STAY_KEYS`.

**Facts** (llama.cpp v1.0.0, `build/linux/llama.cpp`, read 2026-11-21):

1. `--n-cpu-moe N` throws below 0 and otherwise adds one CPU override per block `0..N`
   (`common/arg.cpp` 2730-2738, `common/common.h` 1291-1298): a value above the block count matches
   nothing, but the loop runs `N` times in the instance, so a huge `N` costs memory there.
2. `--n-gpu-layers` takes an integer, `auto` or `all` (`common/arg.cpp` 2773-2789).
3. `--override-tensor` splits on `,` and each rule at its first `=`, trims nothing, and looks the right
   side up **exactly** among the default buffer type names of every device ggml loaded
   (`common/arg.cpp` 229-259; `ROCm0`, `CUDA0`, `Vulkan0`, `CPU`): no `=` or an unknown name throws,
   the instance's model never loads. The list is every device, **not** the `--device` subset.
4. The loader compiles each pattern with `std::regex` (ECMAScript) and, on a match to a non-CPU buffer
   type, uses it as is (`src/llama-model-loader.cpp` 1330-1345): an `override-tensor` (and likewise a
   `device-draft` or `mmproj-device`, parsed by their own `parse_device_list`) can place weights on a
   GPU outside the server profile's `Devices`; the memory check counts only `Devices`. A pattern
   with a leading space (`a=CPU, b=ROCm0`) matches no tensor name and does nothing, silently.
5. The GUI's per-GPU layer sliders are no key of their own: they edit the **`tensor-split` weights as
   block counts** (`pai-app` `gpu_split.rs`: `Layout`, `block_counts`, `set_blocks`; llama.cpp cuts
   `block_count + 1` positions by the normalized weights, under partial offload the first
   `positions - n-gpu-layers` on the CPU), blocks only under `split-mode` `layer`, ratios under `row`
   and `tensor`. The fe reimplements that arithmetic, pinned by `gpu_split.rs`'s test vectors.

#### (1) The model facts: a manager read (`ModelInfo` / `ModelInfoAs`)

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. The manager reads the saved profile's model**, by profile id | one method, one bff route; the memory check's resolution | root parses a header at a path a `pai` member wrote: already true of the memory check | **Chosen** |
| B. The manager reads a path the page sends | a path rule under the models folder | a probe of file names; a second resolution rule | later, if the saved value proves too slow a loop |
| C. The bff reads the file | none on the manager | cannot: `ProtectHome`, and no access across machines | rejected |

`ModelInfo(profile)` / `ModelInfoAs(principal, profile)`, the gate of reading `models.ini` (`control`
asked quietly; the `As` form for the bff's account and a current `pai` member; refused with nothing
read). No section, or `*`: keyed `no-model-profile-named` `[id]`. It resolves `model` exactly as the
memory check does (one shared helper). Outcomes, all a success of the call:

| Case | Reply |
| --- | --- |
| a `FETCH_KEYS` key (`hf-repo`, `model-url`, `docker-repo`) in the section | `info` null, `reason` `model-info-fetched` `[key]`; nothing read |
| no `model` | `info` null, `reason` `model-profile-no-model` `[id]` |
| the path (or a shard) does not exist | `info` null, `reason` `model-info-missing` `[path]` |
| not a regular file, not a GGUF, cut short, over 256 shards | `info` null, `reason` `model-info-unreadable` `[path]`; never the reader's text, so no byte of a non-GGUF file reaches the reply |
| read | `info` = `{blockCount, moe, expertCount, expertUsed, tensors, tensorsTruncated}` |

`blockCount` is `<arch>.block_count`, else the number of `blk.N` blocks; `moe` is `Shape.moe`;
`expertCount`, `expertUsed` the header's, 0 when absent. `tensors` is `[{name, bytes}]` over every
shard in data-offset order, cut at the first row past either bound, then `tensorsTruncated: true`:
20 000 rows (`gguf_shape::MAX_TENSOR_ROWS`) and 917 504 bytes of the rows' JSON
(`gguf_shape::MAX_TENSOR_LIST_BYTES`). The byte bound exists because the pipe's `MAX_FRAME` is 1 MiB
and a GGUF tensor name has no length bound in our reader; the cut is in `pai-core` `tensor_rows`, so
both transports answer the same list. Raising the frame was rejected: it bounds what either side must
buffer from the other. `model` (the resolved absolute path) is set only with `info`. The pipe spells
the counts in snake_case, the bus as `(s, (b has_info, t, b, t, t), (s, as))`, the bff's JSON in
camelCase. The bff route answers as every `As` read (401 `session-*`, a refusal ending the session,
404 `no-model-profile-named`, 503 `client-unavailable` for no manager and the deadline alike, 502
`client-other`); asked on open and after a save that changes `model`, not polled; no cache.

**An `hf-repo` not yet downloaded**: no facts (`model-info-fetched`). Rejected: finding the file in
llama.cpp's cache layout (the layout is llama.cpp's and moves between releases). Since CM4 a profile
holds no `hf-repo` ("An instance serves only its own model profiles").

#### (2) The keys and their rules

- **`n-gpu-layers`**: `0..=blockCount`, "auto" = key absent. **`n-cpu-moe`**: range `0..=4096` in
  `MODEL_PROFILE_INT_KEYS` (fact 1: below 0 never loads; 4096 is `shape_of`'s block cap, so no real
  model is refused and a huge loop is); shown only when `info.moe`.
- **`moe-cache-mib`**: an entry key (`checks::PLACEMENT_KEYS`), editable on the instance profile's
  entry page since brief 95 (a whole MiB, `INT_NON_NEGATIVE`, blank removes it); the model profile
  page carries neither MoE key (`checks::MODEL_PROFILE_KEYS_NOT_ON_WEB`, a body with one is 400). The
  entry save and the Shadow copy (`check_entry_values`, `pai-manager` `service.rs`) refuse a positive
  value under `split-mode = tensor`, judged on the values the write sends, never the stored ones
  (`checks::moe_cache_split`, 422 `moe-cache-with-tensor-split`, no args, `field` `moe-cache-mib` from
  the bff's `refused_of`). The floor (`moe_cache::floor`, `pai-app`) is not judged at the entry save:
  a value below it fails the model's load in the instance, not the save. Later: a size suggested from
  the model's facts, which needs the floor in `pai-core` (decision 4).
- **Draft device and Vision GPU**: `device-draft`, `mmproj-device` with `checks::device_list`; the lists
  from `GET /api/node/devices`, an id the probe lacks kept and flagged, `none` offered for
  `mmproj-device`.
- **`override-tensor`**: the INI value (rules joined by `,`, no spaces); the fe keeps its own copy of
  the canned `KINDS` and an unknown pattern reads as custom, so a drift never rewrites a rule (serving
  `KINDS` from `pai-core` costs a move and a route for a dozen constants: not now). Shape rules in
  `checks::override_tensor`, each keyed: `override-no-pattern` `[n]`, `override-no-device`
  `[n, pattern]`, `override-tensor-space` `[n]` (a leading or trailing space: facts 3, 4),
  `override-bad-device` `[n, device]` (not `[A-Za-z0-9_]+`, or `cpu` in another case than `CPU`). The
  last two run only when the key's line changed (the `known_key_line` exemption), so a hand-written
  value never blocks saving other keys. **Not judged**: the regex itself; Rust's `regex` is not
  ECMAScript, and a bad pattern fails the model's load in the instance, never the manager.

#### (3) The device bound (decision 3)

Refusal `model-profile-device-outside` `[profile, instance, key, device]` (a keyed `checks::Refusal`).
The GPUs a profile names: each entry of `device-draft` and `mmproj-device` (the section's value, else
`[*]`'s, as llama.cpp cascades), and the device of each `override-tensor` rule; `CPU` and `none` name no
GPU. An `-ot` right-hand side is a buffer-type name, but llama.cpp v1.0.0 offers only each device's
own buffer type, named as the device, and refuses any other name, host buffers such as `CUDA_Host`
included (`common/arg.cpp` `parse_tensor_buffer_overrides`), so judging it as a device fails closed on
a value the engine would refuse anyway. Compared case-insensitively with the entries of the instance's
server profile `Devices` (`ggml_backend_dev_by_name` matches so). `Devices` unset: nothing refused;
`Devices = none`: any GPU named is outside. Not judged against the probe. The `device` key itself is
not judged here: the router's `--device` beats it ("DV" says how that is shown). One function,
`checks::devices_outside(section, devices) -> Option<(key, device)>`, called from the manager's render
pass (a refusal reports the instance not converged, "Convergence") and from the entry save, which judges
before writing (422; DV1b 947149db); only a profile that passes the old set and fails the new one is
refused, never re-judging what was already outside. The page also flags such a GPU before the save.

**Security.** No new boundary. The read is the memory check's own (root opening a path a `pai` member
wrote, regular files only, header bounded), answered to a `pai` member through the `As` gate; the reply
carries counts, names and sizes of a GGUF, never other bytes. The device bound makes the server
profile's `Devices` a hard limit on every GPU a profile names, so a `pai` member cannot grow an
instance's GPU set from a model's keys; it fails closed. The keys' failures fall on the instance's model
load (facts 1, 3, 4), never on the manager.

#### (5) Decisions (user, 2026-11-21): 1, 2 and 4 the recommendation, 3 the second option

1. **Which `model` the sliders read**: the saved one; or the unsaved form value, read only under the
   models folder.
2. **An `hf-repo` profile not yet downloaded**: no layer facts; or the facts from the repo's remote
   header read by the bff.
3. **A draft device, vision GPU or `override-tensor` target outside the server profile's `Devices`**:
   flagged on the page, saved; or refused by the manager (chosen), which makes the server profile a
   hard bound on every device a profile names.
4. **`moe-cache-mib` on the web**: later, with its floor moved to `pai-core`; or the range rule only.
   Brief 95 put it on the entry page with the range rule and the tensor split refusal; the floor stays
   in `pai-app`, its move left to the size suggestion.

### Choosing the model file on the web (step 10, "Choosing the model file"): accepted (user, 2026-11-21); built (M1 52b24604, M2 04e085d7, M3 da525bde, M3b b1e52c8d, M4); the profile's Hugging Face keys superseded by CM4 (7c283e7f, 2026-12-06)

The requirement (user, 2026-11-21): on the web model profile page, `hf-repo` offers the GGUF files
(quants) of the Hugging Face repo instead of free text, and `model` offers the GGUF files already in
the models folder. A second source, the director's model store (Part 2, "The model store"), must
fit beside Hugging Face later without a redesign.

**What stands.** The repo listing (`GET /api/hf/files`), the search (`GET /api/hf/search`, (10)), the
node's model files (`GET /api/node/model-files`, `ModelFilesAs`) and the node's Hugging Face account
((9) M5) are built and served. Since CM4 (rule 6 of "An instance serves only its own model profiles",
2026-12-06) no model profile write may hold `hf-repo`, `hf-file`, `hf-repo-draft`, `model-url`,
`mmproj-url` or `docker-repo` (`model-profile-download-key`): a Hugging Face pick is downloaded by
the manager into the models folder and the profile names local paths. So M3b's Hugging Face half,
(10)(d)'s `hf-repo-draft` and (11)'s repo assets are history; the listing, its projectors and drafters,
and the search now feed the download. The wire details are in `crates/bff/README.md`.

**(1) Who calls Hugging Face.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. The bff** (unprivileged `private-ai-bff`, sandboxed unit, already `AF_INET`; Windows `NT SERVICE\private-ai-bff`) | The listing half of `hf.rs` in `pai-core` | A hostile or spoofed answer is parsed by the least privileged process; the caller is already a signed-in `pai` member | **Chosen** |
| B. The manager (root, LocalSystem) | Same move, a new method | Remote JSON parsed as root; the manager gains outbound network for a read the bff can do | Rejected |
| C. A helper run as the engine's account | A child per call, a new seam | No gain over A: the listing writes nothing | Rejected |
| D. The browser, straight to huggingface.co | No backend code | The bff's CSP and the token would have to reach the browser; the node's outbound policy no longer applies | Rejected |

A also suits step 14: a repo's file list is the same from any machine, so the hub's bff lists it and
only the download needs the node.

**(2) The outbound boundary (SSRF).** The browser sends a repo id only, never a URL or a host. The bff
holds it to `valid_repo_id` before any network (`hf-repo-invalid`, nothing fetched), and builds the URLs
from a **fixed** endpoint `https://huggingface.co/`, ignoring `MODEL_ENDPOINT` and `HF_ENDPOINT` (a
mirror can come later as a `bff.ini` key). Its curl profile (`pai-core` `hf`, the URL and headers on
stdin with `-K -`): `--proto =https`, **no `-L`** (a redirect answers `hf-repo-moved`, so no request
reaches a host the answer names; curl cannot restrict a redirect's host, only its protocol:
`--proto-redir`, man curl), `--connect-timeout 10`, `--max-time 20` (under a route deadline of 25 s),
`--max-filesize 16M` (curl 8.4.0 and later also abort an answer of unknown length at the limit; older
copies only refuse a declared length: man curl). At most two listings run at once (`hf-busy`, 429).
Every id and path in the answer stays held to `valid_repo_id` and `safe_repo_path`. Only a session
reaches the route, so an anonymous visitor cannot make the node call out. `pai`'s own `hf.rs` (`-L`,
the endpoint variables, the user's token) stays `pai-app`'s: fine for a desktop user, an SSRF lever in
a service.

**(3) The token.** Public repos first; the node's token is (9) M5. A gated, private or missing repo
answers HF's 401, 403 or 404, all one refusal `hf-repo-unavailable` (args: the repo).

**(4) The models folder.** Per node, the one folder of "One models folder for every engine"
(superseding the 2026-11-21 union of every server profile's `ModelsDir`). The manager walks it
(`ModelFiles` / `ModelFilesAs`: `control` asked quietly, as `Devices`, since the folder is
world-readable and a password prompt for a listing gains nothing; the `As` form for a current `pai`
member): regular files ending `.gguf` (any case), recursive to depth 6, symlinked directories not
followed, dot-folders skipped (`.hf-staging`), at most 5 000 rows and 50 000 entries visited per walk,
either bound ending it with `truncated: true`, a split model shown once as its first shard, a folder
that cannot be read answered as the reply's keyed `error` (`models-dir-unreadable`) and not as the
route's failure. The value offered is the **absolute** path, so it names the same file on every
instance. Risk accepted: a `pai` member is an administrator.

**(5) The routes** (behind a session; errors as `{key, args}`).

- `GET /api/hf/files?repo=<org>/<repo>` answers `{"source":"hf","repo","revision":"<commit>","files":[{"tag","file","shards","size","sha256":"<lfs oid>","sidecars","value","default"}],"projectors":[...],"drafters":[...]}`
  ((11) (c) for the last two). The store will answer the same shape with `"source":"store"` (Part 2),
  so the picker reads either.
- `GET /api/node/model-files` answers `{"source":"local","dir":"<abs>","files":[{"path","size","shards","category"}],"truncated":bool,"error":null|{key,args}}`;
  `category` is the first subfolder under the folder (`models`, `mmprojs`, `mtps`, `dflashs` or null),
  so one reply feeds the model, projector and drafter pickers.
- Keys: `hf-repo-invalid` 400, `hf-repo-unavailable` 404, `hf-repo-moved` 502 (args: the repo),
  `hf-unreachable` 504, `hf-bad-answer` 502 (not JSON, too large, no branch), `hf-tool-missing` 503
  (no curl), `hf-busy` 429; the model files route relays the manager's refusals as every `As` route.

**(6) Caching.** HF listings in the bff's memory, keyed by repo, 10 minutes, at most 64 repos, gone at
restart (a listing is pinned to a commit, so a stale one still names files that exist). Local folders:
no cache.

**M3b, the save from the lists only** (user, 2026-11-23, brief 22E). The web save writes exactly one
source and enforces "listed only" in the bff, at the save, only for a value that differs from the one
on disk (a `model` the GUI or `pai` wrote elsewhere stays saveable while the page leaves it alone): a
changed `model` must be in the manager's walk (`ModelFilesAs`, asked once per save), else 422
`model-profile-model-not-listed` `[path]` `field` `model`; two sources are 422
`model-profile-bad-source`. The manager adds nothing: a `pai` member may already name any path through
`pai` (the same trust). The Hugging Face half (`hf-repo` plus `hf-file` checked against the cached
listing, `model-profile-file-not-listed`, the user accepting a save failing while HF is unreachable)
is gone since CM4b: `model-profile-file-not-listed` no longer exists, and the bff fetches nothing at a save.

**(8) Decisions (user, 2026-11-21): the recommended answer to each.** 1. Public repos only now; the
token with item 13's machine-wide state (became (9) M5). 2. Every models folder of the node's server
profiles, grouped by folder (superseded the same day by "One models folder for every engine"). 3.
Hugging Face only, a fixed endpoint, no mirror.

**(9) M5: the Hugging Face token by authentication: accepted (user, 2026-12-03); built (M5a e014d67a
to M5h ab5ceca5, M5f 80775c91, M5g 3efe314c, M5j 3a6a4500).** The user's words (translated,
2026-11-21): "Of course the token towards Hugging Face will then be handled through authentication."
Their answers (2026-12-03): the device code flow; the scope `gated-repos` only; one public OAuth app of
the project, its client id the default and `bff.ini` overriding it; one account per node. `pai`'s own
downloads keep the user's own `HF_TOKEN` and never read the node's. This replaces the proposal of
2026-11-21, including its `LoadCredential=` and a bff-readable `hf.ini`. Open: M5i, the user's real
check (no account connected yet: `DEFAULT_CLIENT_ID` is `None`); `protected_file.rs` has written no
`hf.ini` on a Windows machine.

**Facts, read on 2026-12-03** (huggingface.co/docs/hub/oauth, .../hub/security-tokens,
huggingface.co/.well-known/openid-configuration, the huggingface_hub client `utils/_oauth_device.py` and
`utils/_auth.py` on its main branch, RFC 8628; "seen" is a request sent that day).

| Fact | Source |
| --- | --- |
| `POST /oauth/device` (`client_id`), then `POST /oauth/token` (`grant_type=urn:ietf:params:oauth:grant-type:device_code`, `device_code`, `client_id`); a public app sends no secret; an app can be created without one | docs/hub/oauth |
| The reply's `interval` may be missing (5 s), `expires_in` 900 s in the client's fallback and in the CLI guide; `authorization_pending` and `slow_down` (+5 s) go on, `expired_token`, `access_denied` and any other code stop; timeouts and 5xx back off and go on until the code expires | RFC 8628 3.2, 3.5; huggingface_hub |
| `{"error":"invalid_client"}` 400 from `/oauth/device` with an unknown client id; `{"error":"invalid_grant"}` from `/oauth/token` with an unknown device code | seen |
| `grant_type=refresh_token`, `refresh_token`, `client_id`; the answer may carry a new refresh token (else the old one stays); `invalid_grant` means expired or revoked; the client refreshes when less than 24 h are left and retries a transient failure after 5 min | huggingface_hub |
| Access token lifetime of the device flow: **not documented** (`expires_in` in the answer is the truth); the 8 hours in the docs are the token exchange's | unverified, measured at the first real connect |
| `scope` in the device request: optional in RFC 8628 3.1; Hugging Face's docs and client send none. Whether a requested `scope` is honoured: unverified | as said |
| `POST /api/credentials/revoke` `{"credentials":[...]}`, no `Authorization`: revokes OAuth access and refresh tokens, a refresh token takes its access tokens along; the account is notified by email | docs/hub/security-tokens (the metadata lists no revocation endpoint; this one is not OAuth's) |
| An OAuth token starts with `hf_oauth_`; a malformed one answers "Invalid Compact JWS", so it is a JWT (inferred) | docs; seen |
| **A bad token is 401 even on a public repo** (`/api/models/<public>/refs`: 401 with a bad token, 200 with none) | seen |
| **A gated repo answers 401 to an anonymous `/refs`** (three repos) | seen |
| `GET /api/whoami-v2` takes the OAuth token; it is heavily rate limited. Whether it names the user with `gated-repos` alone: unverified | docs/hub/oauth; huggingface_hub `whoami` |

**llama.cpp's gap (v1.1.0).** `common/hf-cache.cpp` `is_valid_hf_token` takes `hf_` plus
alphanumerics, 37 to 256 bytes; an `hf_oauth_` JWT fails it, so a gated repo's listing went without the
token. The engine carries `patches/llama.cpp/0007-hf-oauth-token.patch` (M5f: also `hf_oauth_` plus
`[A-Za-z0-9._-]`, at most 8192 bytes, no control character; upstreaming is the user's call). The router
copies its environment at its start (`server-models.cpp` 419) and its models inherit it.

**Where the secret lives.** Two files in the framework's config folder, both written by the manager only,
temp file created with its final rights, fsync, rename, under `writing`.

| File | Holds | Linux | Windows |
| --- | --- | --- | --- |
| `hf.ini` | `[Hf]` `AccessToken`, `RefreshToken`, `IssuedAt`, `ExpiresAt` (Unix seconds), `Scopes`, `Account`, `ClientId` (the one that obtained it: a refresh must use it) | `/etc/private-ai/hf.ini`, 0600 root:root | `config\hf.ini`, protected DACL at creation `D:P(A;;FA;;;SY)(A;;FA;;;BA)`: `config\`'s inherited ALL SERVICES read must not reach it |
| `hf-token` | `[Hf]` `AccessToken`, `ExpiresAt` | `/etc/private-ai/hf-token`, 0640 root:`private-ai` (the pattern of `INSTANCE_GROUP`) | `config\hf-token`, inherits `config\`'s DACL: ALL SERVICES read, so any service on the machine running as a virtual account can read it (a limit, stated) |

Both are kept apart from `bff.ini` and `manager.ini` (0644). `hf-token` is replaced first, then `hf.ini`;
a clear removes `hf-token`, `hf-token.tmp`, `hf.ini.tmp`, `hf.ini` in that order (`hf.ini` last, so an
interrupted clear still shows a record). A leftover temp file's tokens are not revoked at Hugging Face
(accepted). A crash between the two leaves an access token the instances may use and an older pair;
the next refresh rewrites both.

Alternatives not taken: `LoadCredential=` with an absolute path (the unit is in the **engine's** package,
so every change restarts the instances; a missing absolute path fails the start unless `SetCredential=`
gives a default; the same user reads it in the end; Windows has none). `LoadCredential=` of the whole
`hf.ini` would also hand llama-server the refresh token. The manager refreshing: it would put an
internet client in the root process.

**Verbs** (D-Bus and pipe, bff account only; every one else `NotAuthorized`; the log names the verb and
`hf.ini`, never a value; in `pai-core` the tokens are `pai_core::hf::Token`, whose `Debug` is `***`; the
wire requests hold the record's text and derive no `Debug`).
- `SetHfTokenAs(principal, record)`: principal rule only (`is_bff` and a current `pai` member; no plain
  form, polkit never asked). Replaces whatever is there.
- `ClearHfTokenAs(principal)`: same; removing what is absent is ok.
- `HfCredentials() -> record or none`: `is_bff` with no principal, the one call that answers a secret.
- `RefreshHfToken(expected, record)`: `is_bff`, no principal (no user is there in the background).
  `expected` is the SHA-256 hex of the refresh token being replaced; a mismatch or no record is
  `Changed`, nothing written. It cannot create a record and keeps `Account` and `ClientId`.
- The manager judges each record: tokens ASCII graphic, no quote, backslash, `;` or `#`, at most
  8192 bytes; times are integers, `IssuedAt < ExpiresAt`; `ClientId` `[A-Za-z0-9-]{1,64}`; `Account`
  `[A-Za-z0-9._-]{0,96}`; `Scopes` only `gated-repos`, `openid`, `profile`. Refusal `hf-token-invalid`
  with no args (an arg could carry the token).

**The client id.** `pai_core::hf_account::DEFAULT_CLIENT_ID: Option<&str>`, `None` until the user has
registered the app; `bff.ini` `[Hf] ClientId` overrides it (blank is unset; read at each start of a flow,
so no restart). Unset or malformed: `POST /api/hf/account` is 409 `hf-client-id-missing` /
`hf-client-id-invalid`, nothing sent. A client id is public, not a secret.

**The bff's outbound calls** go through its own runner (`curl -q -sS -K -`, https only, no `-L`, the
fixed endpoint, 10 s / 20 s, 16 MiB). `bff_curl_post_config(url, body, content type)`: the body is a
`data-raw` line **on stdin**, values percent-encoded by us and passed through `curl_value`; only
`oauth/device`, `oauth/token`, `api/whoami-v2` (GET) and `api/credentials/revoke` are asked. `verification_uri`
must begin `https://huggingface.co/`, else 502 `hf-bad-answer`. Answer bodies are parsed, never logged.

**Routes** (behind a session; the mutating ones under the existing `Origin`/`Host` guard).
- `GET /api/hf/account` -> `{configured, connected, account, scopes, expiresAt, state, flow}`;
  `configured` is a client id set, whether or not a record is held; `state`
  `none|ok|refresh-failed|expired`; `flow` `null`, `{"state":"other"}` for another session's, or the
  owner's `{state: pending|denied|expired|failed, key, userCode, verificationUri, expiresIn}`. Never a
  token or a device code. The page polls this read; it moves no idle deadline.
- `POST /api/hf/account` (empty body) -> 202 and the owner's `flow`; another session's pending flow is
  409 `hf-flow-running`.
- `DELETE /api/hf/account/flow`: the owner cancels; 204; another's is 409 `hf-flow-running`.
- `DELETE /api/hf/account` ("Disconnect" below): clears the record, then revokes the **refresh** token
  best-effort (200 `{"revoked": bool}`; the local clear stands either way). The page says Hugging Face
  sends an email, and with `revoked: false` says to remove the app in the Hugging Face settings.
- Keys: the two above, `hf-flow-running` 409, `hf-flow-denied`, `hf-flow-expired`, `hf-flow-ended`,
  `hf-flow-failed`, `hf-scope-too-wide`, `hf-bad-answer` 502, `hf-unreachable` 504, `hf-tool-missing`
  503, `hf-client-rejected` (HF's `invalid_client`), 502.

**The flow.** One per bff process, in memory: the session id, the principal, the device code, the
interval, the deadline (`expires_in`, capped at 900 s). One background task polls: it waits the interval
(5 s at least) **before** each request, adds 5 s on `slow_down`, doubles after a transport failure, stops
at the deadline. Before each poll and again before the write it checks the session is still there
(without renewing it) and the flow is still this one (an id), so a cancel or a sign-out ends it. On
success: the answer's `scope` (absent means as requested, RFC 6749 5.1) may hold only the three
scopes above, else the tokens are revoked and the flow is `hf-scope-too-wide`; `expires_in` and
`refresh_token` must be there, else `hf-bad-answer`; one `whoami-v2` for the name (its failure leaves `Account`
blank, still connected); then `SetHfTokenAs` with the session's user: a user who has left `pai` is
refused and the tokens are revoked. A bff restart drops the flow: press again. The request sends
`scope=gated-repos`; if HF refuses the field at the first real connect, it goes (the app's own scopes
then decide and the check above still holds).

Rulings after M5d's review (2026-12-03; they win over the paragraph above):
- **Locks.** Order `record_lock`, flow, sessions; the listing cache's is a leaf. The flow lock is never
  held across a manager or HF call, `record_lock` never across an HF call.
- **The press.** The device request, the move to Pending and the poll's start run in one task that
  outlives the request. It moves only a flow of its own id still in Starting whose owner is alive; else
  the device code is dropped (nobody polls it) and a press still waiting answers 409 `hf-flow-ended`.
  A Starting flow lapses when its owner has left or it is older than `HF_TIMEOUT` (a task that died must
  not hold the one slot). The handler waits `HF_TIMEOUT`, then 504 `hf-unreachable`. A second press
  during Starting has no code to show: 409 `hf-flow-running`, the same session included.
- **Cancel.** The owner's Starting or Pending flow is dropped (204). Another's, or one being written, is
  409.
- **Disconnect ends the flow, whoever owns it**: `disconnect`, under `record_lock`, once the clear landed,
  ends a Starting or Pending flow as `failed`, `hf-flow-ended` (the owner sees it, the others `null`). The
  one exception to "another's is 409": otherwise the node reconnects minutes after an administrator
  disconnected it. A clear that did not land ends nothing.
- **Finish.** `whoami-v2` first, the flow still Pending, so a cancel, a sign-out or a disconnect during it
  counts. Then one hold of `record_lock`: claim under the flow lock (id, owner alive, deadline, Pending to
  Writing), release the flow lock, `SetHfTokenAs` with its re-read and repair; when it landed, empty the
  listing cache, then clear the flow; when not, end the flow. A refused user's session ends after the
  locks. A sign-out after the claim does not stop the write. On an error the re-read shows did not land:
  an older record held is written back with `RefreshHfToken` (its own digest; this repairs `hf-token`),
  none held is cleared, then the new tokens are revoked.
- **The flow ends before any revoke**, so the page does not wait on HF. A pair that was not written is
  always revoked: claim lost, set failed, user refused, scope too wide, bad answer (below). An `Io`
  answer of a write does not mean nothing was written: the bff re-reads `HfCredentials` before it
  revokes a pair.
- **A pending refresh pair** is left to the tick, which settles it against the new record by its table.
  Caveat: a failed whoami leaves `Account` blank, so the tick may take the same account for another and
  revoke the old pair (documented to take only the access tokens issued with it), or take two accounts
  with a blank name for one and leave the old pair unrevoked, held by nobody. Accepted.
  A connect over a held record does not revoke the replaced pair. The page offers it only where that pair
  is refused or expired (an expired one's refresh token may still be live at HF: accepted).
- **Poll answers** of `/oauth/token`. A well-formed `error` is read on any 4xx: pending, `slow_down`,
  `access_denied`, `expired_token` as in the facts, `invalid_client` ends `hf-client-rejected`, any other
  code ends `hf-flow-failed`. With none: a transport failure, 429 and 5xx double the wait up to 300 s,
  **never below the interval**, and an answer restores the interval; every other answer (3xx, a 4xx with no code)
  ends `hf-flow-failed`. huggingface_hub keeps polling on a 4xx with no code; here a press again is cheaper
  than 15 min of polling a proxy's error page.
- **`/oauth/device`**: transport, 429 and 5xx are `hf-unreachable`; `invalid_client` on 400 (seen) or 401
  (RFC 6749 5.2 allows it) is `hf-client-rejected`; anything else is `hf-bad-answer`.
- **A 200 from `/oauth/token` that is refused** (lifetime, a malformed or missing field): revoke its refresh
  token if well formed, **else its access token if well formed**, else nothing; `hf-bad-answer`.
  `AnswerError::Bad` carries that token, `Debug` `***`. In the refresh parser it carries none (the rule
  under "Refresh" stands).

**Refresh.** One task and one lock in the bff: at start and every 5 min, when
`ExpiresAt - now < min(24 h, (ExpiresAt - IssuedAt) / 2)`. Under the lock it re-reads `HfCredentials`,
asks HF, writes with `RefreshHfToken`. `invalid_grant`: `state` `refresh-failed` in
memory, no more tries for that refresh token; the access token is used until `ExpiresAt`, then `expired`.
Any other failure: the next tick. If HF rotated the pair and the bff died before the write, the refresh
token is lost: it ends `expired` and the administrator connects again (accepted; nothing leaks).

Rulings after M5c's security review (2026-12-03):
- **One short lock for the record** (`record_lock`, apart from the tick's `turn`, never held across a
  call to HF): the tick holds it around `RefreshHfToken` and its re-read, DELETE around its read and
  clear, the flow around `SetHfTokenAs`. So a refresh lands before DELETE's read (DELETE revokes the new
  pair) or after its clear (`Changed`). A re-read after `Ok` would not close that race and is not made.
- **Any answer but `Ok`** (`Changed`, `Io`, `Unavailable`, a lost answer, the rest alike) puts the new
  pair in memory as pending, with the digest of the token it replaces, and settles it at once under the
  lock by a re-read. A tick with a pending pair settles it first and asks HF nothing until it is settled:

  | The re-read | Then |
  | --- | --- |
  | the whole pair (access and refresh) is held | landed: drop the pending pair, revoke nothing |
  | its refresh token is held with another access token, no rotation | not landed: compare-and-swap again at the next tick; never revoke |
  | the replaced refresh token is held | `hf-token` may already hold the new access token and the old refresh token may be spent: never revoke; compare-and-swap again at the next tick |
  | no record, or a record of another `Account` or `ClientId` | revoke the pending refresh token, drop the pair |
  | another pair, same `Account` (both blank included) and `ClientId` | drop without revoking (whether HF ties the grants of one account together is undocumented) |
  | the re-read fails | stay pending; the next tick |

  Never revoke a refresh token equal to the held one. A pending pair is lost with the process (accepted).
- **No `refresh_token` in a refresh answer** keeps the old one (RFC 6749 6; huggingface_hub); the device
  flow's parser keeps requiring one.
- **`ScopeTooWide` on a refresh**: the new refresh token is revoked when it came and differs from the
  held one, else the new access token alone; the held tokens are never revoked. Nothing is written and
  the held refresh token is marked refused (`refresh-failed`). `AnswerError::ScopeTooWide` therefore
  carries the tokens; their `Debug` is `***`.
- A 200 that does not parse gives nothing to revoke: the next tick asks again.

**Disconnect.** One blocking task does it all under `WriteState`: take `record_lock`, read the record,
`may_write`, clear the record, `landed`, empty the listing cache (also emptied before), end the flow
("The flow"), take the pending pair if there is one, release the lock, revoke its refresh token and the
read record's. It ends whatever the handler does. The handler waits `WRITE_TIMEOUT` (15 s): not asked is
503 and the task never clears; asked is 504 and the task goes on; landed waits `HF_TIMEOUT` (25 s) more
for `revoked`, then answers 200 `{"revoked": false}`. `revoked` is the read record's revoke.
- The read first: `Io` (an unreadable or malformed `hf.ini`) still clears, with `revoked: false`.
  `NotAuthorized` is the bff's own account refused: 502 `client-not-authorized`, the session stays;
  `Unavailable` is 503; any other is 502 `client-other`. None of those three clears.
- The clear's error is re-read only for `Io`, `Unavailable` and a lost answer (`Other`): no record means
  it landed. Any other error, a record still there, or a failed re-read answers the clear's error and
  revokes nothing. `NotAuthorized` from the clear is the user's: 403, the session ends.
- A listing is kept only if its generation is checked under the cache's lock, which `clear` holds when it
  moves it on.

**The listing** sends the access token only while `now < ExpiresAt`. A 401 or 403 with the token is
asked **once more without it**, because a bad token breaks public repos too; the second answer stands.
The token's read is bounded at 2 s (`HF_TOKEN_TIMEOUT`, apart from `MANAGER_TIMEOUT`): a manager that
does not answer by then gives no token and the listing goes on anonymously, `HF_TIMEOUT` still bounding
the whole. The tree cache is emptied on connect and on disconnect, and by a disconnect made while a
read runs (a generation number), so no gated listing outlives the account. One account per node: every
signed-in administrator sees the gated listings it opens (the user's choice).

**The instances.** `run-instance` (never `save-slots`, `wait-ready` or the probes) reads `hf-token` and
sets `HF_TOKEN` on llama-server's command when the file is readable, `ExpiresAt` is in the future, and
the environment has no `HF_TOKEN`, `MODEL_ENDPOINT` or `HF_ENDPOINT` (an administrator's own token wins;
a mirror must never be sent it: `launch.rs` `HF_GUARD_VARS`). Any other case starts the server with no
token and one journal line keyed, no value, except when `hf-token` is confirmed absent and none of the
three variables is set: silent. It is environment only: not in the argv, `launch@<id>.ini`, the
`applied` record or the shown command line, so nothing becomes `pendingRestart`. Known limit: a running
router keeps its token; after its expiry **new** downloads, public ones included, are 401 until a
restart (cached models still load); the same after a disconnect, whose revoke kills that token, and
after a refresh if HF ends the replaced access token (unknown: M5i). The manager restarts nothing for
it. If the measured lifetime is under 24 h, the patch must read the file per request.

**Threats.**

| Attacker | Can | Cannot |
| --- | --- | --- |
| Another local user | nothing: 0600, 0640, `ps` shows no secret (stdin, environment) | read a token; call a verb (`is_bff`) |
| A web visitor without a session | nothing (401) | start, see or cancel a flow |
| Another administrator | disconnect, connect their own account, list with the node's | see the user code of a flow they did not start |
| A compromised instance (`private-ai`) | read the access token (gated-repos, public gated repos only, until it expires) | refresh it; read `hf.ini` |
| A compromised bff | use the account until disconnected; it already vouches for any `pai` member | reach another host through our curl profile by a redirect |
| A phisher who makes an administrator approve a code | connect the **victim's** account to the phisher's node (RFC 8628 5.4); the approval page names the app | reach this node |
| HF, or whoever breaks TLS, answering badly | a 502 | a redirect, a foreign `verification_uri`, an unbounded body, a wider scope |
| root, Administrators, LocalSystem | everything (accepted) | |

Secrets also cross the system bus (manager to bff): only root may monitor it (dbus-daemon, BecomeMonitor).
Plain HTTP on a LAN address of `[Bff] Bind` exposes the session cookie as today; the user code seen there
is useless without the session, a captured session can disconnect or connect another account.

**Packaging.** No conffile, no `bff.ini` change on upgrade, no unit change for the bff or the instances.
Upgrades keep both files. Deb: the core's `postrm purge` removes the two files and their `.tmp` (purge
otherwise keeps the whole configuration: the exception is the secret). Rpm: `%postun` on the last erase
(`$1` 0) removes the same four. Windows: an uninstall **keeps** them (a MajorUpgrade uninstalls first, so
a `RemoveFile` would sign the node out at each upgrade); the docs say to disconnect first. A downgrade
to a release without M5 leaves both files unread. macOS: no manager and no bff; `pai` reads the user's
`HF_TOKEN`.

**Left: M5i, the real check** (the user): register the app (huggingface.co/settings/applications/new:
no secret, scope `gated-repos`; a redirect URI if the form insists, `http://localhost`, never used by
the device flow) and give the client id or put it in `bff.ini`; accept the terms of one gated GGUF repo;
connect on this node, note `expires_in`, `scope`, whether `whoami-v2` names the account, one gated
listing and one gated download; whether an access token is still accepted after its refresh
(`whoami-v2`, the next day); disconnect.

**(10) Searching Hugging Face and the optional file fields (brief 38, user 2026-12-04): built (38H1
c2c9aa4f, 38H2 15e66194, 38K 8f0fb69e); 38K's `hf-repo-draft` half superseded by CM4.** The
requirement: a Hugging Face search from the web (38H) and the projector and the draft model as file
fields (38K). Engine and service facts (the engine's clone at **v1.1.0**):

| Fact | Source |
| --- | --- |
| Every spelling of an option, dashes removed, is a preset key, so `mmproj`, `model-draft` and `hf-repo-draft` are keys `--models-preset` accepts | `preset.cpp` 251-261 (`get_map_key_opt`), 317-324 |
| `--hf-repo-draft` is an alias of `--spec-draft-hf` (also `-hfd`, `-hfrd`), on the server: "Same as --hf-repo, but for the draft model" | `arg.cpp` 4045-4050 |
| `--model-draft` (alias of `--spec-draft-model`) sets the draft's path AND its `hf_file`, "used if --spec-draft-hf is set"; an explicit draft file beside a draft repo turns off the repo's sidecar resolution | `arg.cpp` 4336-4342, 551-557 |
| With no `spec-type` set, a draft repo is probed for every sidecar type (MTP, DFlash, EAGLE3, DSpark) to infer the type | `arg.cpp` 393-402 |
| `--mmproj` is on the server; a set `mmproj` path stops the automatic projector download of an `hf-repo` model | `arg.cpp` 37-42, 2552-2559, 386-387 |
| The router drops none of the three keys (`unset_reserved_args` lists TLS, API key, router keys and, for the base preset only, the model) | `server-models.cpp` 285-300 |
| Hugging Face's API bucket is 500 calls per 5-minute fixed window for an anonymous caller, **per IP address**; downloads (`/resolve/`) are a separate bucket of 3 000; a token moves the calls to the account's own budget (1 000 free) | https://huggingface.co/docs/hub/rate-limits (read 2026-12-04) |

**(a) `GET /api/hf/search`: the trust boundary is the listing's (2).** Browser to bff: a session and a
`pai` member as every route; bff to huggingface.co: the bff's runner, unchanged. What crosses:
- **Out**: `q` held to `parse_query` (trimmed, spaces folded, 1 to 200 characters, no control
  character), then percent-encoded byte by byte (RFC 3986 unreserved kept), so no quote, space or
  newline reaches the curl config or the URL; `sort` is one of three words mapped to fixed literals
  (`downloads`, `likes`, `lastModified`), never the browser's text. Else 400 `hf-search-invalid`,
  nothing fetched. The fields are one `expand%5B%5D=<field>` each (`downloads`, `likes`,
  `lastModified`, `gated`, `siblings`, `gguf`); no `private` (no token, so no private row).
- **Back**: remote JSON parsed by the least privileged process; every `id` held to `valid_repo_id`, a
  failing row dropped; numbers read as `u64` or absent; `updated` only when it parses as an RFC 3339
  time; quant tags derived by `quants_of`. The search answer is **display only**: no field of it is
  written anywhere; a pick goes through `GET /api/hf/files` of the chosen repo, so a forged search row
  can at worst show a wrong label.
- **A spec is not a query**: a `q` that `parse_spec` accepts answers 200 with `"spec": "<org>/<repo>"`,
  `repos` empty and nothing fetched, so the page opens the quants step without a TypeScript copy of the
  repo rule.
- **No token** (the brief's H.6, accepted): the search finds the same public rows either way; searches
  spend the node's per-IP budget, not the account's.
- **Bounds**: a cache of the answered rows per `(q, sort)`, 10 minutes, 32 entries; its own pool of
  **2** searches at once beside the listings' 2 (at most 4 curl children), the third 429 `hf-busy`; a
  **node-wide window of 100 searches per 300 s** that reach Hugging Face (cache hits not counted), the
  101st 429 `hf-rate-limited` with nothing fetched. Why the window: the 500 per 300 s are shared per IP
  by every listing (2 calls each) and the account's checks; 100 leaves room for 200 listings. HF's own
  429 is 429 `hf-rate-limited`; no answer 504 `hf-unreachable`; not JSON, not an array, over the cap 502
  `hf-bad-answer`; no curl 503 `hf-tool-missing`.
- **Attackers.** A visitor without a session: 401, nothing fetched. A `pai` member (or a stolen
  session): at most 100 searches per 5 minutes to one fixed host; cannot choose the host, the scheme, a
  redirect or a header. A hostile or spoofed Hugging Face: 16 MiB of JSON into the unprivileged bff,
  ids held, labels only. Fails closed: any parse doubt drops the row or answers `hf-bad-answer`.

**(b) The `gguf` field: requested** (a preference). Without it a row loses `params` and `kind` (the MoE
or dense marker); about 5 times the bytes (319 KB against 58 KB for 30 rows, measured in the brief),
still far under 16 MiB; dropping it is a one-line change.

**(c)** The search helpers live in `pai_core::hf` (the bff links `pai-core` only); `pai-app` keeps its
own `search` (its `Curl` with `-L`, the endpoint variables, the user's token) calling them.

**(d) The save of `mmproj` and `model-draft`**: a changed value must be a path of the manager's walk
(`ModelFilesAs`, asked once per save), else 422 `model-profile-model-not-listed` `[path]` with `field`
the key; a value the body leaves alone is not checked. The `hf-repo-draft` half (checked against the
cached listing, "one draft source") was built and is history since CM4.

**(11) The projector and the draft from the main model's repo (defect 19c, brief 40; user
2026-12-04): built (19c-K1 d00f28c7, K2 6fdb1405, K3 b607b459, K4 befa8cb3, 19c-Fb 98730b77); its
profile keys superseded by CM4 (7c283e7f).** The user's decisions (questionnaire, 2026-12-04): projector
None under a repo main model is really none (`no-mmproj = true`); the projector a **free pick** among
every projector file of the main model's repo; the draft a free pick among the repo's drafter sidecars
(MTP, DFlash, DSpark, Eagle3) **and** its separate model files. Built as keys of the profile
(`mmproj-url` bound by the manager to `mmproj = <models dir>/mmprojs/<org>/<repo>/<file>`, keyed
`model-profile-bad-projector-url`; `hf-repo-draft` with a repo `model-draft` and its `spec-type`),
these keys are refused on every write since CM4: a pick is downloaded by the manager and named by its
local path. What stands: the listing's `projectors` and `drafters` (below) and the engine facts.

Engine facts, clone at **v1.1.1** (`common/arg.cpp`, `common/download.cpp`, `common/preset.cpp`,
`common/speculative.cpp`, `tools/server/server-models.cpp`, that tag's lines):

| Fact | Source |
| --- | --- |
| No key names one projector file of an `hf-repo`: only `mmproj` (a path), `mmproj-url` (a URL) and `mmproj-auto` / `no-mmproj`; the automatic one is `find_best_sibling(all, primary, "mmproj")` and runs only while `no_mmproj` is false and neither `mmproj` nor `mmproj-url` is set | `arg.cpp` 2564-2586, 394-395; `download.cpp` 876-886 |
| `no-mmproj = true` in a preset is read as `mmproj-auto = false` (a negated spelling inverts the value) | `preset.cpp` 263-277 |
| `no_mmproj` gates only the automatic download: a set `mmproj` path is still loaded by the child, while the router's capability read skips it | `arg.cpp` 394; `server-context.cpp` 1250; `server-models.cpp` 384 |
| `mmproj-url` downloads to `mmproj` when that is set, else to `<LLAMA_CACHE>/<last URL segment>`, a flat name two repos' `mmproj-F16.gguf` would share | `arg.cpp` 495-505, 524-530, 337-341 |
| A URL download sends a HEAD each load: same ETag or a failed HEAD keeps the file; a changed ETag **deletes the file at that path** and downloads again; parent folders are created | `download.cpp` 354-404 |
| The bearer token goes with a URL download only when the URL's scheme, host and port are the model endpoint's and the token starts `hf_` (`hf_oauth_` does); the node's token is withheld when `HF_TOKEN`, `MODEL_ENDPOINT` or `HF_ENDPOINT` is inherited | `arg.cpp` 420-434; `crates/core/src/launch.rs` `HF_GUARD_VARS`, `instance_hf_token` |
| `model-draft` sets the draft's path **and** its `hf_file`; beside `hf-repo-draft` the file is matched exactly in the repo's tree (its shards with it), downloaded into the HF cache, and the sidecar search is off; llama.cpp's own router reads the pair the same way | `arg.cpp` 4348-4354, 559-565, 647-651; `download.cpp` 846-856; `server-models.cpp` 799-816 |
| With no `spec-type`, the type is inferred from the draft GGUF **before** the downloads run, on the path as written: a repo file is not on disk yet, so nothing is inferred and no speculator runs | `arg.cpp` 587-594, 712-735; `speculative.cpp` 3343-3354 |
| A same-repo `hf-repo-draft` with no file and no matching sidecar loads the full model at the tag as the draft | `arg.cpp` 647-651 (brief 40 section 0) |
| Drafter kinds by file-name keyword: `mtp-`, `dflash-`, `eagle3-`, `dspark-`; `spec-type` names `draft-mtp`, `draft-dflash`, `draft-eagle3`, `draft-dspark`, `draft-simple` (a plain model); a DFlash-family type must match the draft's head | `download.cpp` 696-702; `speculative.cpp` 2937-2942, 3380-3398 |

**(a) Projector from the repo: the options as weighed** (history; the ETag fact is why a downloaded
file needs a path of its own). A: `mmproj-url` alone, rejected (two repos' same-named projectors
overwrite each other at every ETag change, two children of one router race on one file). B (chosen):
`mmproj-url` plus a derived `mmproj` under `mmprojs/<org>/<repo>/`, bound by the manager so a `pai`
member cannot make the instance's account fetch into any path it can write, deleting what was there.
C: a patched engine key, rejected (a fifth patch refreshed at every release; dropping it later makes
the router refuse the whole `models.ini`).

**(c) `GET /api/hf/files` additions** (pure, `build_listing` / `document`; `pai_core::hf`
`projectors_of`, `drafters_of`, `drafter_kind`):
- `projectors: [{file, size, sha256, url}]`: every unsplit `.gguf` whose **file name** (not its folder)
  holds `mmproj`, so each file of the tree is in exactly one of `files`, `projectors` and `drafters`;
  sorted by path.
- `drafters: [{file, kind, specType, shards, size, sha256}]`: every first shard whose file name holds a
  drafter keyword, sorted by `file`; `kind` `mtp|dflash|dspark|eagle3`, `specType` `draft-<kind>`. A
  separate draft model is one of the `files` rows (`draft-simple`).
- Each row's `sidecars` gains `drafter: {kind, file} | null`, what llama.cpp pairs with that row at its
  tag (`find_best_sibling` per kind, in llama.cpp's order MTP, DSpark, DFlash, Eagle3, `arg.cpp`
  567-583), for preselecting only.

**Trust boundaries** (as they stand). Browser to bff: session, `pai` member, every repo value bound to
the cached listing (fixed endpoint, no redirect), every node path to the walk. Instance to
huggingface.co: none from a profile key since CM4; the manager's download is "An instance serves only
its own model profiles". A hostile Hugging Face answer: names held to `safe_repo_path` and `.gguf`, URLs
built by us.

### One models folder for every engine (user, 2026-11-21): accepted (user, 2026-11-21), `/var/lib/private-ai/models`

**Status**: built 2026-12-02 and 03 (F1a 000d1c44, F1b c01a46f2, F2a 15d92f20, F2b 9e0a57c2, F3a
ea2e4463, F4a c3de9778, F4b 66b94233, F4a2 9fa41a5a, F3b 7e7d4ea0, F3c 3458d9fd, F5 26bfdb49, the fill
with M1 to M4 39969c79); installed on this node on 2026-12-03 with the migration, `[Node] ModelsDir =
/mnt/data/llama.cpp`; the Windows folder and its rights checked in the installers CI only.

The user's words (2026-11-21, translated): one models folder per node shared by every engine
(llama.cpp now, Strata later), and `[Server] ModelsDir` leaves the server profiles ("unica e basta").
`StateDir` is untouched. Amended by the user on 2026-12-01 ((6) below): the folder is a node setting,
filled once by the migration, not a fixed path.

**What exists and why.** The node's models folder is `manager.ini`'s `[Node] ModelsDir` when it names
an absolute folder, else the per-OS default (`paths::default_models_dir`: Linux
`/var/lib/private-ai/models`, Windows `%ProgramData%\private-ai\models`); macOS has no manager and keeps
the per-user `~/.llama.cpp`. The manager reads it for `ModelFilesAs` (the picker's walk) and answers it
to `pai` through the plain, ungated read `ModelsDir()`; `run-instance` reads it at each launch and
passes it to llama-server only as `LLAMA_CACHE`, so it is also where an `hf-repo` download lands. A
model profile's `model` stays a path anywhere (absolute or relative to the instance's directory): only
where the framework puts and lists files is fixed. Under the manager a server profile's `ModelsDir` is
read past and never rendered (F5); `ServerConfig.models_dir`, its check and `pai server set
--models-dir` stay for macOS's `Direct` only, and under the manager that flag is refused with a keyed
text naming `manager.ini`.

**(1) The default folder, owned by the framework.** `PRIVATE_AI_DATA_ROOT` redirects it to
`<root>/models` for the tests.

| OS | Path | Created by | Owner and rights |
| --- | --- | --- | --- |
| Linux | `/var/lib/private-ai/models` (user, 2026-11-21) | `private-ai-framework-core`, the tmpfiles.d entry `private-ai.conf` applied by its postinst and rpm `%post` after `systemd-sysusers` | `d /var/lib/private-ai :0751 private-ai private-ai -` (an existing home keeps its mode: "The home's mode" below), `d /var/lib/private-ai/models 2775 private-ai pai -` and `a+ /var/lib/private-ai/models - - - - d:group:pai:rwx` (tmpfiles.d(5): `d` adjusts an existing directory's mode, `a+` adds ACL entries): the instances' account `private-ai` writes (an `hf-repo` download), members of `pai` write (a download as themselves), setgid and the default ACL keep what either creates group `pai` and group writable, everyone reads |
| Windows | `%ProgramData%\private-ai\models` | the framework's MSI | SYSTEM and Administrators full, ALL SERVICES (`S-1-5-80-0`, every instance's virtual account) modify, the local group `pai` modify, Users read; removed only when empty |
| macOS | per user, `~/.llama.cpp` | nothing | the user |

The rights apply to the default folder only: a folder the administrator names keeps the rights it
has, and the manager never creates or re-permissions it. The default ACL replaces a unit-wide
`UMask=0002`: only what is created in the models folder becomes group writable, so a `pai` member can
delete what an instance downloaded while the instance's other files keep their modes. The engines'
earlier folders (`/var/lib/llama.cpp/models`, `%ProgramData%\llama.cpp\models`) stay created by
llama.cpp's packages until a llama.cpp release, since a node setting may name them.

**Opening the service user's home.** `/var/lib/private-ai` is `private-ai`'s home (sysusers entry).
systemd re-applies `StateDirectoryMode=` to every listed `StateDirectory=` at each start (systemd.exec(5),
"The innermost specified directories will have their access mode adjusted"), so the instance template
lists only the data root, `StateDirectory=private-ai/.local/share/private-ai` (0750, re-applied), and a
new home's mode comes from the tmpfiles line. The models folder must never be a `StateDirectory=`:
systemd would chown it back to `private-ai:private-ai` (same page, the recursive ownership change),
dropping the group `pai`.

**The home's mode** (user, 2026-12-03: an existing mode is left alone; never remove a bit). The
tmpfiles line's mode is `:0751`: `:` applies it only when the folder is created (tmpfiles.d(5);
systemd 252, its NEWS). The packages are built and documented on Ubuntu 26.04 (systemd 259); a systemd
older than 252 is not supported by this line (what it does there is not checked). After it, the
core's `.deb` postinst and rpm `%post` run `chmod o+x /var/lib/private-ai`, which only adds: a 0750
home becomes 0751, 0755 stays 0755, an admin's 0700 becomes 0701 at the next core install. Rejected:
`0751` (narrows 0755 at each boot), an omitted mode (tmpfiles.d(5): 0755 for a new folder, listable),
an `o::x` ACL line (replaces the `other` entry, so narrows).

| Event | 0755 home (this node) | 0750 home |
| --- | --- | --- |
| core install or upgrade | 0755 | 0751 |
| boot, any `systemd-tmpfiles --create` | 0755 | unchanged |
| instance start, llama.cpp's unit with F4b (1.1.0+pai3 on) | 0755 | unchanged |
| instance start on an older unit (`StateDirectory=private-ai ...`, up to 1.1.0+pai2) | **0750** | 0750 |

No framework package can stop the last row: llama.cpp's package is installed first. The data root is
still a `StateDirectory=` at 0750, so systemd re-applies that at each instance start even where an
admin opened the tree: what an admin opens is the admin's choice, and nothing but that start closes it.

What 0751 exposes and what stays private:

- **Exposed**: any local user may *traverse* the home, not list it; an entry is reachable only by a
  name already known, and then only as far as that entry's own mode allows. The models folder is
  meant to be read. Other entries created in the home with the default umask (0755 folders, 0644
  files) become readable to anyone who guesses the name; today that is an earlier `LLAMA_CACHE`
  default `~/.llama.cpp`, model files only. Any future file holding a secret must not sit loose in
  the home.
- **Private**: the data root `.local/share/private-ai/` (0750, re-applied at each start), with every
  instance's state folder and conversation snapshots under `state/<id>`; the home's listing; nothing
  else of the manager's lives there (its files are in `/etc/llama.cpp`, `/etc/private-ai`, root only).
  The parents `.local` and `.local/share` are created by systemd with its default mode (unverified).

**The Windows rights** (decided 2026-12-02). The folder's `CreateFolder` carries a core `PermissionEx`
SDDL (`D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)(A;OICI;0x1301bf;;;S-1-5-80-0)`) and
one `util:PermissionEx User="pai"` with the rights of 0x1301bf (modify), inheritable; no `GenericRead`
(the reference says it fails). Why not the group in the SDDL: it could be named as
`<[%COMPUTERNAME]\pai>` (FormattedSDDLText), but the account must exist when the object is secured
(MsiLockPermissionsEx table), folders are created at 3700 (suggested InstallExecuteSequence) and Util's
`ConfigureGroups` is ordered only before `InstallFiles` (4000): a first install could end in error 1943.
`util:PermissionEx` is applied by `SchedSecureObjects`, after `InstallServices` (5800), so after the
group. Why the two combine: Util reads the folder's DACL, sets this one trustee's entry and writes it
back keeping it protected (`secureobj.cpp`: `SetEntriesInAcl` with `SET_ACCESS`, the
`SE_DACL_PROTECTED` test), so a repeat adds no second entry; MSI forbids `MsiLockPermissionsEx` only
beside `LockPermissions`, and Util has its own table. The Util sources read are WiX `main`, not the
pinned 7.0.1. Sources: [util:PermissionEx](https://docs.firegiant.com/wix/schema/util/permissionex/),
[PermissionEx](https://docs.firegiant.com/wix/schema/wxs/permissionex/),
[Util's scheduling](https://github.com/wixtoolset/wix/blob/main/src/ext/Util/wixlib/UtilExtension_Platform.wxi),
[secureobj.cpp](https://github.com/wixtoolset/wix/blob/main/src/ext/Util/ca/secureobj.cpp),
[MsiLockPermissionsEx](https://learn.microsoft.com/en-us/windows/win32/msi/msilockpermissionsex-table),
[FormattedSDDLText](https://learn.microsoft.com/en-us/windows/win32/msi/formattedsddltext),
[sequence](https://learn.microsoft.com/en-us/windows/win32/msi/suggested-installexecutesequence),
tmpfiles.d(5).

**(2) `ModelsDir` leaves the server profiles.**

| Option | What a file still holding `ModelsDir` does | Verdict |
| --- | --- | --- |
| **A. Read past, never rendered under the manager**, so the line vanishes at the next save | Loads; the key changes nothing; gone after a save | **Chosen**: no save is blocked by an old line |
| B. Refused by the manager on a server file write | Every save of that profile fails until the line is removed by hand | Rejected |
| C. Kept and ignored | The form shows a key that does nothing | Rejected |

**(3) The picker.** `ModelFilesAs` lists the one models folder alone:
`{"source":"local","dir":"/abs","files":[...],"truncated":false,"error":null}`. The manager keeps the
walk (the bff could read the folder itself, but the director of step 14 lists a node's folder through
the manager, so one path serves both).

**(5) Decisions (user, 2026-11-21).** 1. Linux path `/var/lib/private-ai/models`, the service user's
home opened to at least 0751 (amended 2026-12-03: an existing mode is kept) (the architect had
recommended `/var/lib/private-ai-models`). 2. The instances and the members of `pai` write. 3. macOS
keeps the per-user `~/.llama.cpp`.

**(6) Amendment (user, 2026-12-01): a node setting, filled by the migration.** "No migration" no
longer held once 2.99.1 was released with this node's `server@default.ini` naming `ModelsDir =
/mnt/data/llama.cpp`: a fixed path would have moved where downloads land and what the picker lists.
So there is still one folder per node, shared by every engine, but as a node setting.

- **The setting**: `[Node] ModelsDir` in `manager.ini`, one manager file for the node's settings (file,
  mode, writers and readers: [DATA-MODEL.md](DATA-MODEL.md#21-where-each-file-is-who-writes-it-who-reads-it)).
  Users cannot read it on Windows, hence the unauthenticated `ModelsDir()` for `pai`; `run-instance`
  reads it, so a hand edit applies at the instance's next start.
- **Validation**: a relative path, an empty path or a `;` is logged (`node-models-dir-refused`, on the
  gated `ModelFiles` only: the ungated `ModelsDir()` logs nothing, or any local caller could fill the
  journal) and the default folder is used. That fails safe: downloads go to a folder the package
  created, never a path the manager made up. `ModelsDir()` answers the setting, the default for a
  refused value (the folder the instances launch with), or the empty text with no key.
- **`pai`**: download, scan and `delete --delete-files` take the manager's answer; a **failed call**
  (no manager, a transport error, a manager without the method) is an error and nothing is written; a
  refused **value** is not a failed call.
- **The fill** (part of the re-key's step 1b, M3 of the reslice below, run once at the 2.99.2 manager
  start): which folder it writes, and when: [DATA-MODEL.md](DATA-MODEL.md#4-migrations), "The fill".

**The rule until UL0** (under the manager, history: the precedence while the slices landed): the node
setting when `manager.ini` has the key (a refused value gives the default folder, logged); else the
server profile's `ModelsDir`; else the engine's old folder. Since F5 the profile's key is not used:
the node setting, else the default folder.

### Tags on model profiles (user, 2026-11-22, `PLAN.md` "Tags on model profiles"): built (MT1 88392b2b, MT2 65bae318, MT3 c54aa648, 2026-12-03), a side record

The requirement: a model profile carries tags, shown as chips with suggestions as instance tags are (fe
brief 15), for (1) labels and a filter on the web Models page, (2) routing: the gateway and the
director pick a model by tag, (3) the model list the API offers to clients. (1) is built; (2) and (3)
are designed below and not built (the gateway carries no tags today).

**(1) Where the tags live: decided, a side record.** Options weighed: (a) llama.cpp's native `tags`
preset key (`--tags`, "informational, not used for routing", `common/arg.cpp`; a reload unloads a
running model whose `tags` changed; the architect's recommendation: no new method, the tags travel with
the section); (b) a framework key stripped at render; (c) a comment line; (d) a side record. **The user
chose (d)** (2026-11-22). What it gains: llama-server never sees a tag, so a tag change is never a
preset change (no restart, no unload at a reload), and `models.ini` keeps llama.cpp keys only. What it
costs: a manager method and route, and keeping the record in step with the pool's ids.

- **The record**: `model-tags.ini`, keyed by the model profile id, written by the manager only, orphans
  pruned after every pool write (format, matching and mode:
  [DATA-MODEL.md](DATA-MODEL.md#21-where-each-file-is-who-writes-it-who-reads-it)). A hand edit of the
  pool leaves an orphan until the next pool write (accepted, a label only); a rename writes only the
  name key, so tags never move.

**(2) Grammar and checks.** `checks::tags_rule` (at most 8, each 1 to 32 of `a-z0-9-`, no
duplicate), refusal `server-bad-tags` (`field` `tags`), applied before the record is read, so a refused
list writes nothing. The record is written as `Tags = a,b` (no spaces), parsed with `tags_list`. A
hand-written bad list is shown as read and replaced whole at the next write. The charset excludes `;`,
`#`, `,` and spaces, so no comment-marker or injection case reaches a value; the record never reaches
llama-server's argv or a shell.

**(3) Manager, `pai-core`, bff.**
- `pai-core` `model_tags.rs` (pure, texts in and out): `tags_of(record, id)`, `set(record, id, tags)`
  (the section's `Tags` replaced, or removed for `[]`), `prune(record, pool)`.
- **`SetModelProfileTags(profile, tags)`** `(sas)`, and `SetModelProfileTagsAs(principal, profile,
  tags)` for the bff (the `As` rule). Guarded as `set_instance_tags`: `configure`, `writing` lock, one
  action record. Refusals: `server-bad-tags`; `no-model-profile-named` `[profile]` when the pool does not
  hold the id (`*` is never a profile id); `Io`. Writes the record only: no render, no pool file.
- A failed prune write fails the pool write's call with `Io` after the pool write landed (the orphan
  is harmless and the next write retries).
- `GET /api/profiles/model` rows and the page document carry `tags: [string]` (a missing record is
  `[]`). **`PUT /api/profiles/model/{id}/tags`** `{"tags": [string]}`: 204; 404 `no-model-profile-named`;
  422 `server-bad-tags` `field` `tags`; 400 `tags-malformed`; 401, 403 (ending the session), 503, 504,
  502 as every manager-backed write. No revision: the record is not the section, so a chip save leaves
  the page's section revision valid. `tags` stays out of the model profile save's key list.
- **Restart: none** (user, 2026-11-22).

**(5) Suggestions: one vocabulary** (user, 2026-11-22). The instance, server profile and model profile
tag fields all suggest the union of the three, from reads the fe already makes; no backend.

**(6) The gateway and the client list** (designed, not built).
- llama-server's own `/v1/models` carries no framework tags. The gateway's `GET /v1/models` was to carry
  `tags` from the record (`model_tags::tags_of`, the field name llama-server uses); its list is read
  from the backends' `GET /v1/models` since "The gateway" (2026-12-03), so the tags would be joined
  there. A client talking to an instance's port directly sees no tags. Tags are visible to every API
  client the gateway admits.
- **Routing by tag: `"model": "tag:<tag>"`** (user, 2026-11-22). A profile name never holds `:`
  (`checks::valid_model_profile_id`), so the prefix cannot shadow a name. Among several served profiles
  with the tag, the gateway sets the order (proposed: one already loaded on a running instance, then
  the first by name); none is the unknown-model answer.
- The director (step 14) copies the record's sections with the profiles it pushes (a profile copied
  without its section arrives untagged).

**Trust boundaries.** Tags are written only by a `pai` member through the manager (`configure`; the
bff as the signed-in user through the `As` method), judged by the manager, which fails closed (a
refused list writes nothing; an unknown id writes nothing). Readers are signed-in administrators, any
manager client, and later API clients through the gateway, who learn the tags and nothing else.

**(8) Decisions (user, 2026-11-22).** 1. A side record, not llama.cpp's `tags` key (the architect had
recommended the key). 2. A tags-only save asks no restart. 3. One shared vocabulary for instance,
server profile and model profile tags. 4. Routing by `"model": "tag:<tag>"`.

**(9) Amendment (2.99.2 re-evaluation, 2026-12-01).** The record is keyed by the model profile's
generated id ("Amendment: generated ids for every profile"); MT1 to MT3 were built after UR2, so it was
born keyed by id and needed no migration. The pool is `models.ini` alone (`models.ini.disabled` is
retired), so the prune reads `models.ini` only. `assignments.ini` and `assign::rows` are retired (IP4f).

### About and node info (user, 2026-11-22, `PLAN.md` "About and node info"): built (AN1 bf3fd3da to AN5 8246d596, 2026-11-22), the manager reads the node

The requirement: the web About page shows only the framework's version and the operating system, with
its version, of the machine the web service runs on (the node's bff today, the director's in step 14).
The host name and the engine and GPU runtime versions move to the node's page, which also shows every
engine's version, the node's OS and kernel, and per GPU the kernel driver's and the Vulkan driver's
versions. The engine probe gives no driver version (`--list-devices` prints name, description and
memory only; `ggml_backend_dev_props` has no driver field), so the manager reads the host itself.

**Facts and where the manager reads each.**

| Fact | Linux | Windows |
| --- | --- | --- |
| OS name, version | `/etc/os-release`, else `/usr/lib/os-release`, never both: `NAME`, `VERSION_ID` (os-release(5)) | `RtlGetVersion` (ntdll): `"Windows"`, `<major>.<minor>.<build>` (Microsoft Learn, RtlGetVersion; chosen over `GetVersionEx`, whose answer depends on the caller's manifest) |
| Kernel | `uname(2)` release | the same `<major>.<minor>.<build>` |
| Engines and runtimes | the packages' versions files, read by the bff (`pai_core::versions::installed`; a new engine appears when its package writes its file) | the same |
| Kernel driver, one row per GPU | each `/sys/bus/pci/devices/*` whose `class` is `0x03xxxx` (VGA and 3D controllers, so a compute card, or NVIDIA without `nvidia-drm`, is listed): the bus id, `vendor`, the bound driver (the `driver` link's last component, which points into `bus/pci/drivers/`, kernel ABI `sysfs-bus-pci`) and `/sys/module/<driver>/version`, present only when the module sets `MODULE_VERSION` (kernel ABI `sysfs-module`): ROCm's DKMS amdgpu and NVIDIA's `nvidia` do, an in-tree amdgpu, i915 or xe does not, so `version` is `null` and the fe shows the kernel; a driver whose module is named otherwise gives `null`, never a wrong version | each present device of the display class, through `CM_Get_DevNode_PropertyW`: `DEVPKEY_Device_DriverVersion` (the INF `DriverVer`), `DEVPKEY_Device_DriverProvider`, `DEVPKEY_NAME`, and the bus id from `DEVPKEY_Device_BusNumber` and `DEVPKEY_Device_Address` |
| Vulkan driver, per GPU | a child process `pai-manager vulkan-probe` (below): per physical device not of type CPU, `vkGetPhysicalDeviceProperties2` with `VkPhysicalDeviceDriverProperties` (`driverName`, `driverInfo`; core in Vulkan 1.2, else `VK_KHR_driver_properties`) and `VkPhysicalDevicePCIBusInfoPropertiesEXT` (`VK_EXT_pci_bus_info`) for the bus id (docs.vulkan.org refpages) | the same child; the loader `vulkan-1.dll` comes with the GPU driver |

**Recorded at the AN1 review (2026-11-22).**
- **A row's `driver` and `version` are each OS's own driver identity, not one meaning.** Linux: the
  kernel module bound and its `MODULE_VERSION`. Windows: `DEVPKEY_Device_DriverProvider` (a company
  name) and `DEVPKEY_Device_DriverVersion`. Accepted: Windows exposes no kernel module name a user would
  recognise, the service name (`DEVPKEY_Device_Service`, `amdkmdag`) says less than the provider, and
  `DriverVer` is the version the vendor's installer and Device Manager show (Microsoft Learn,
  DEVPKEY_Device_DriverProvider, DEVPKEY_Device_DriverVersion). The fe labels the pair "driver" and
  "version", never "kernel module".
- **The Windows bus id assumes domain 0** and splits `DEVPKEY_Device_Address` as device in the high
  word, function in the low word (Microsoft Learn, DEVPKEY_Device_Address). Unverified on hardware: a
  host with a second PCI segment would show a wrong id and its Vulkan row would not join, which
  degrades to an unmatched row, never a wrong driver on another GPU unless two segments carry the same
  bus, device and function. To check on the first Windows machine with a GPU.

**The Vulkan reader.**
- **Options.** (a) **A hidden subcommand `pai-manager vulkan-probe`, run as a child** under an 8 s
  bound, printing one JSON document that the manager parses with caps (chosen). The child links `ash`
  (`loaded`: `Entry::load` opens the platform's loader at run time, so nothing links against
  libvulkan): an ICD that hangs or crashes kills the child, not the manager, and the bound frees the
  caller. (b) **In the manager's process**: every ICD (vendor code) loaded into the long-lived root
  service, where a hang or a crash takes the manager down. (c) **The engine's probe**: no driver field;
  a patch to `--list-devices` would be ours to carry on every release. (d) **`vulkaninfo`**: not shipped
  by our packages. (a) has the device probe's exposure (it already loads the same ICDs as root);
  dropping the child to the `private-ai` user is a possible later hardening.
- **Fallbacks, each a fact, never an error:** no loader or no ICD (`VK_ERROR_INCOMPATIBLE_DRIVER`)
  gives `"vulkan": "none"` and `vulkan: null` on every row; a child that times out, crashes or prints
  what does not parse gives `"failed"`; a device below 1.2 without `VK_KHR_driver_properties` gives
  `driver` and `info` `null`; a device without `VK_EXT_pci_bus_info` cannot be joined and becomes its
  own row. `driverVersion` is not sent: its encoding is the vendor's, while `driverInfo` carries the
  readable version.
- **Join.** A Vulkan device whose bus id matches a kernel row fills that row's `vulkan` (and its `name`
  when the row has none); an unmatched one is appended with `driver` and `version` `null`. The rule
  lives in `pai-core`, so the director gets the same rows.
- **The child's document** (`pai_core::vulkan`): one JSON line, `{"vulkan": "ok"|"none"|"failed",
  "gpus": [{"pci", "name", "type", "driver", "info"}]}`; `pci` in sysfs' form (`0000:03:00.0`), a key
  left out or a text over 256 bytes is `null`, a document over 4 MiB, not JSON, or with another status
  word is `failed`. A node whose only devices are of type `cpu` (llvmpipe) answers `none`. The two
  extensions are **device** extensions (Vulkan refpages, "Extension Type"), so the child asks
  `vkEnumerateDeviceExtensionProperties` per device before chaining either struct, and creates its
  instance with an `apiVersion` of 1.1 or more. The child runs as the manager's account and inherits
  its environment.
- **Cost and cache.** The Vulkan answer is cached for 10 minutes; concurrent callers share one run (the
  `ProbedGpus` serial-probe pattern). The OS, kernel and sysfs or CfgMgr32 reads are not cached.

**The manager method: `NodeInfo` / `NodeInfoAs`.** One read, gated exactly as `Devices` (`control`
asked quietly; the `As` form only from the bff's account for a current `pai` member), because it may
spawn a child. Answer: `{"os": {"name", "version", "kernel"}, "vulkan": "ok"|"none"|"failed", "gpus":
[{"pci", "vendor", "name", "driver", "version", "vulkan": null | {"driver", "info"}}]}`, every text field
a string or `null`; `vendor` the PCI vendor id as 4 lower-case hex digits; rows in bus id order, kernel
rows first. Bounds: os-release up to 4 KiB, each sysfs value up to 128 bytes of printable ASCII
trimmed, each Vulkan string up to 256 bytes, at most 32 rows; a value outside these is `null`. A plain
method rather than a field of `Devices`: the device list is the engine's view and its cold probe can
take 30 s, the node info is the host's and polled. Step 14: the director calls the node manager's
`NodeInfo` over the mutual TLS channel and answers `GET /api/nodes/{node}` with the same object.

**The bff's routes.**
- `GET /api/version`, the About read: `{"version", "name", "os": {"name", "version", "kernel"}}`. `name`
  is the bff machine's host name (added 2026-11-22, brief 18 section 9): the shell reads the
  navigation's host name here, so it never waits on `/api/node`'s manager call. The bff reads `os`
  itself with the same `pai-core` reader (the readers need no privilege: the bff's unit hides `/dev`
  and `/usr/lib/modules`, not `/etc` or `/sys`, systemd.exec(5)). No manager, idle deadline unmoved,
  401 or 200. In step 14 the director's bff answers its own machine here.
- `GET /api/node`, the node's page: the bff's `{"name", "api", "version", "engines"}` plus `os`, `vulkan`
  and `gpus` from `NodeInfoAs` as the signed-in user. A polled read: the session is peeked (idle
  deadline left alone) and its identity is the `As` principal. **Manager down or slow: a partial 200,
  not 503** (preference: the host name and versions must not vanish with the manager): `os`, `vulkan`
  and `gpus` `null` (unknown, distinct from `gpus: []`) plus `"nodeInfo": {"key":
  "client-unavailable"|"client-other", "args": []}`. A refusal of the user ends the session (403
  `session-not-administrator`). Bound: `NODE_INFO_TIMEOUT` = 10 s (the child's 8 s plus the reads),
  below the fe's 15 s for a `GET`. No session: 401 `session-required`, the manager not asked.

**Trust boundaries.** The bff to the manager is the existing `As` boundary; the manager to its child is
a process it spawns from its own executable, reading only stdout, capped and parsed as untrusted text.
A signed-in administrator learns more fingerprinting detail (kernel, driver versions), behind the same
session; nothing reaches a visitor. A caller without `control` cannot make the manager spawn the child.
Fails closed: an unreadable or malformed value is `null`, never a guess, and no reader failure fails
`/api/node` as a whole.

**Decisions (user, 2026-11-22).** 1. The manager reads the node facts, through `NodeInfo` /
`NodeInfoAs` (the architect had recommended the bff). 2. The Vulkan driver per GPU is included, read
by the manager (the architect had recommended leaving it out). 3. About reads `/api/version` with `os`
added. The architect's calls within them: a plain method gated as `Devices`, a child process for the
Vulkan read, a partial 200 for `/api/node` when the manager is down, a 10-minute cache of the Vulkan
answer.

### Create, clone and delete model profiles from the web (user, 2026-11-22, `PLAN.md` "Create and delete model profiles from the web"): built (MP1 823a7c3a, MP2 76163d10, MP3 as 22C1 9be42038 and 22C2 5d7c6dd9, W1 d1f3375c, W2 57666cb2), amended by "Instance profiles" and "Amendment: generated ids for every profile"

The requirement (user, 2026-11-22): the web creates a model profile from a name and its model file or
Hugging Face repo, or as a copy of an existing profile's settings; it deletes one only when nothing
uses it, else the manager refuses naming the users; deleting drops its tags. As built first, a profile
was born switched off in `models.ini.disabled` and the delete required it switched off and assigned to
no instance; since the instance profiles (IP4f 3a378163) the pool is `models.ini` alone, a new profile
lands in it listed by no instance profile (so it renders in no launch), and the delete is refused while
an instance profile's entry lists it. Since the generated ids the create draws the id and takes a name
(`CreateModelProfileNamed`, N5 bffe840a, N5t 3d14a28b); the model profile writes are gated `tune` since
"Unattended clients".

**(1) One create method with an optional source, or a separate Clone.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. `CreateModelProfile(profile, from, values)`**: `from` a source id or `""`, `values` the file pick | One method, one route, one refusal set | Two shapes in one call: the shape rule must be exact | **Chosen** |
| B. `CreateModelProfile(profile, values)` and `CloneModelProfile(profile, from)` | Two methods, two `As`, two routes or one route dispatching | More wire to test | Rejected: the checks, lock and writes are the same |
| C. No manager method: the bff writes the pool with `WriteFileIf` | No manager code | The delete rule would be the bff's, judged on a stale read and bypassed by any `pai` member's own `WriteFile`; "never overwrites" too | Rejected: the rule belongs where the lock is |

**(2) The manager methods** (each with its `As` form, answered only to the bff's account for a current
`pai` member; the `writing` lock; one action record, `create_model_profile` / `delete_model_profile`; a
refusal writes nothing).

**`CreateModelProfile(profile, from, values)`**, D-Bus `(ssa(ss))`, `As` `(sssa(ss))` (principal first);
the named form draws the id and answers it. `values` is the file pick, keys llama.cpp reads: `model`,
or `hf-repo` with an optional `hf-file`. Checks, in order:
1. Before the lock, no file read: the **shape**. Exactly one of `from` (non-empty) and `values`
   (non-empty); `values` keys only `model`, `hf-repo`, `hf-file`, each once; `model` xor `hf-repo`;
   `hf-file` only with `hf-repo`. Otherwise `model-profile-bad-source [profile]`. Then each value: not
   empty after trimming spaces and tabs, **no control character** (a newline would add a section to
   the file the manager builds), no Unicode space at an end, else `model-profile-bad-text [key]`; a `;`
   or `#` is `comment-markers [key]`. The manager fails closed here: the bff checks the same, but a
   member may call D-Bus directly.
2. Under the lock: the **id** rule (`invalid-model-profile-id`); the pool read (absent is empty, any
   other failure `Io`).
3. **Taken** in any letter case: `model-profile-name-taken`. A create never overwrites.
4. **The source** (copy only): `from` must be a pool id; absent, or `*`, is `no-model-profile-named
   [from]`. `[*]` is the pool's global section and is never copied.
5. **The section**: a new one is `[<id>]` and one `key = value` line per value, sorted by key, in the
   file's line ending. A copy is the source section's bytes (comments, key order, every key) under the
   new header, its trailing blank lines left out and its name key dropped (N2). Appended to the pool;
   listed by no instance profile, so it renders nowhere.
6. **The pool write** with every existing check. A `model` file is not checked for existence here: an
   unlisted profile renders nowhere, and the checks judge the file when an instance profile lists it.
7. **Tags**: the source's tags for a copy, `[]` for a new profile (which also drops a hand-left orphan
   section). A failure here is `Io` after the profile landed (a label).

An edge accepted: a source section holding a hand-written `;` or `#` in a free-text value is refused at
copy as `comment-markers [key]`; the administrator edits the source first.

**`DeleteModelProfile(profile)`**, D-Bus `(s)`, `As` `(ss)`. Under the lock: a name the pool does not
hold, or `*`, is `no-model-profile-named [profile]`; one an instance profile's entry lists (a
`[<profile>/<model>]` section of `instance-profiles.ini`) is **`model-profile-assigned [profile,
"<a>, <b>"]`** naming those instance profiles; an unreadable file is `Io`, never "unused". Then the pool
without every section of that id (any letter case), written with every check; the tag prune drops its
section in the same call. Nothing renders.

**Errors and keys.** All refusals are keyed `checks::Refusal` (`ManagerError::Invalid`): no new
`ManagerError` variant, so D-Bus, the pipe and `ClientError` carry them unchanged. Keys of this record:
`model-profile-bad-source`, `model-profile-bad-text`, `model-profile-assigned`; reused:
`invalid-model-profile-id`, `model-profile-name-taken`, `no-model-profile-named`, `comment-markers`,
`model-profile-no-model`. (`model-profile-enabled`, the switched-on refusal, retired with the switch.)

**The `model` rule loosened** (decision 1): `checks::model_profile_section` requires a non-blank
`model` **or** one non-blank `checks::FETCH_KEYS` key (`hf-repo`, `model-url`, `docker-repo`), in
`pai-core`; it applies to every pool write.

**Wire.** Pipe: `{"method": "CreateModelProfile", "profile", "from", "values": {<key>: <string>}}` (`from`
`""` for none, `values` `{}` for none; any other type or a missing field `BadRequest`), `{"method":
"DeleteModelProfile", "profile"}`, their `As` with `principal`. The manager sorts `values` by key before
building anything (JSON object order differs per build). `ManagerClient`: `create_model_profile(profile,
source: &ModelProfileSource)`, the enum `From(id)` / `Model(path)` / `Hf { repo, file: Option }`, and
`delete_model_profile(profile)`.

**Atomicity, revisions.** Each call is one critical section under `writing`. A create killed after the
pool write leaves a profile with no tags; a delete is one atomic file write plus the prune. No revision
on either route: a create never overwrites, and a delete is judged on the state under the lock; a
retried create answers 409, a retried delete 404, so a timeout's ambiguity is visible.

**(3) The bff routes** (each 401 `session-required` with no session and nothing asked, 403
`session-not-administrator` ending the session, 503 `client-unavailable` before the call was handed
over, 504 `client-timeout` after it, anything else 502 `client-other`):
- **`POST /api/profiles/model`** `{"id": string, "from": string}` or `{"id": string, "values":
  {"model": string} | {"hf-repo": string, "hf-file"?: string}}` (the `id` field carries the name since
  the named creates): 201 `{id}`. 400 `model-profiles-malformed` for a body it cannot read (not an
  object, a non-string, an unknown field, both or neither of `from` and `values`, a `values` key outside
  the three, a control character); 422 `invalid-model-profile-id` `field` `id`; 422 `comment-markers`
  `field` the key; 422 `no-model-profile-named` `field` `from`; 422 `model-profile-no-model` /
  `model-profile-bad-source` (`field` `values`); 409 `model-profile-name-taken`. Values trimmed of spaces
  and tabs.
- **`DELETE /api/profiles/model/{id}`**: 204; 404 `no-model-profile-named`; 409 `model-profile-assigned`
  `[id, instance profiles]`. The current route detail, the linked files' delete included, is in
  `crates/bff/README.md` "The create and the delete".

**One timeout answer for every bff write** (W1, W2, 2026-11-23). Every bff write answers 503
`client-unavailable` when no manager answers the connect or the limit runs out before the call is
handed over, and 504 `client-timeout` once the call was handed over and its outcome is unknown, a
manager `Unavailable` (a broken stream, a missing reply) after the hand-over included. Every write runs
under the write limit, not the 5 s read limit: the run verbs, the boot switch and the tags write
included. Reads keep 503.

**Trust boundaries.** Browser to bff: the session and `pai` membership as every write route. bff to
manager: the `As` rule. Local client to manager: the gate (`tune` since "Unattended clients"). The
manager builds file lines from caller text, so it judges every byte itself (shape, control characters,
comment markers, the id charset) before the lock and refuses before writing; ids never build a path
(the pool file is a fixed name). An attacker with a session can create unlisted profiles (nothing runs
until an instance profile lists one, itself a guarded write) and delete unlisted ones (what the rule
allows); without a session, nothing.

**Decided (user, 2026-11-22):** 1. Create from `hf-repo` now, with the `model` rule loosened
(recommended: the picker writes `hf-repo` anyway and llama.cpp downloads it). 2. A copy carries the
source's tags (recommended: tags label the settings being copied, and a new profile is listed by no
instance profile, so `tag:` routing cannot reach it until an admin acts).

### Instance labels (user, 2026-11-23): built (IL1 a1fcf259, IL2 5ec6cf8f, the web UI 17f f70d6315 and 17f2 4c53fb56), a label beside a fixed id

The user's words (2026-11-23, translated): "at some point let me rename the instance too (if it still
makes sense, since for me the instance is engine + port)". **Kept**: the id, which names the unit
(`llama.cpp@<id>`), the Windows service and its virtual account, the `instances.ini` section, the state
folder and the log; it never changes after create. **Added**: one framework key, `Label`, in the
instance's `instances.ini` section, written only by the manager. Rejected: a real rename of the id (a
new Windows account SID, state and log moved, journal history left under the old unit, a halfway rename
to recover) and a name derived only from engine and port as the only name (it changes with the address,
and two stopped instances could once share a port).

- **What the web UI shows**: the display name ("The display name" below); the wording and layout are
  the designer's (brief 16, 17f, 17f2: a pencil after the page heading).
- **The text rule** (`pai-core` `checks::instance_label`): spaces and tabs trimmed at both ends; then
  empty, or 1 to 64 characters with no control character and no `;` or `#` (the INI reader would cut
  the value), and not of the form `<engine> :<digits>` (the generated ids amendment). Refusal
  `instance-bad-label` `[label]`, or `comment-markers` `[label]`.
- **Empty clears it**: `SetInstanceLabel(id, "")` removes the `Label` line; never an empty key.
- **Unique on the node** (preference: two rows with one name defeat the point of a name): a label equal
  to another instance's, ignoring letter case, is refused `instance-label-taken` `[label, other]`,
  judged under the manager's write lock.
- **Who**: `configure`, as `SetInstanceTags`; works while the instance runs (no render, no restart).
  The `As` form for the bff. One action-log record per call. Trust boundaries unchanged.
- **Protocol**: `SetInstanceLabel(instance, label)` `(ss)` and `SetInstanceLabelAs` (principal first),
  `NoInstance` for an id the record lacks; `ListInstances` rows carry `label` (empty string when unset
  on D-Bus, `null` on the pipe). The bff: `PUT /api/instances/{id}/label` `{"label": string}`: 204; 400
  `instance-malformed`; 422 `instance-bad-label` / `comment-markers` `field` `label`; 409
  `instance-label-taken`; 404 `client-no-instance`; the write timeout rule.

#### Amendment: generated ids, instances named by label or engine:port (user, 2026-11-27): built (UL1a fcc73dc1, UL1b 9d95cacf, the re-key M5 and M6 19c0d758, M8 860cca19, the clients V2c b174ca47, V3a 3a7e32ac, V3b d9f5bfce, V4a 33f4d2d0), installed on this node 2026-12-03

**The requirement** (user, 2026-11-27):
1. The user never types or sees an instance id. The manager generates it at create.
2. It stays fixed when the port changes, as the stable key of the unit (`llama.cpp@<id>`), the Windows
   service and its virtual account, the state folder, the log and the `instances.ini` section.
3. Every user-facing reference names the instance by its label, else `<engine> :<port>`.
4. engine:port is unique on the node at every moment.
5. (corrected by the user the same day, replacing "existing ids stay") Existing instances lose their
   ids at the migration: every instance gets a generated id.

**Decisions.**
- **The id** (user, 2026-11-27, replacing a 32-hex UUID): 8 random lowercase hex digits from the OS's
  random source, which fits every path, unit, service and section rule; the rule and its source:
  [DATA-MODEL.md](DATA-MODEL.md#ids-and-names). The Windows virtual account `NT SERVICE\llama.cpp_<id>`
  is 18 characters; type-checked only, no Windows CI run starts an instance.
  - **Collisions** (user, 2026-11-27): 2^32 values make a clash rare but possible, so the manager draws
    under its `writing` lock and draws again on a clash; what each draw skips:
    [DATA-MODEL.md](DATA-MODEL.md#ids-and-names), "What each draw checks".
- **Uniqueness**: on one node, **the port is unique per engine** whatever the host. That is stricter
  than a binding rule, which would let `127.0.0.1:23620` and `192.168.1.5:23620` coexist; the stricter
  rule is what makes `<engine> :<port>` a name.
  - `CreateInstance` and `SetInstanceAddress` refuse a port another instance of the engine holds,
    with `AddressInUse`, its argument the holder's display name.
  - A label must not have the form `<engine> :<digits>`, so a label never reads as another
    instance's fallback: `instance-bad-label`. Labels stay unique ignoring case.
- **The display name**: the label, else `<engine> :<port>` (`ids::instance_display`,
  [DATA-MODEL.md](DATA-MODEL.md#ids-and-names)). The manager puts display names, never ids, into every
  refusal argument that names an instance (`instance-profile-in-use`, the in-use holders,
  `AddressInUse`, `instance-running`), so `pai` and the bff show them as they come.
- **The API keeps the id as an opaque handle in URLs** (`/api/instances/{id}/...`, `#/instances/<id>`).
  Addressing by engine:port would let a port change between a list and an action reach another
  instance. The id is in every row for the links and is never shown.
- **`CreateInstance(engine, instanceProfile, label, hostname, port)`**: no id argument; an empty
  `port` makes the manager propose one (the engines' range of "Default TCP ports"). It answers the new
  id and the port.
- **`ListInstances`** rows: `{id, engine, label, hostname, port, display, instanceProfile, state,
  converged, reason, pendingRestart}`.
- **`pai`** takes an instance as `<label>`, `:<port>` or `<engine>:<port>` (`--instance`), resolved
  through `ListInstances`; with none given, the node's only instance, else it asks for `--instance`.
  Its output names the display name.
- **`default`'s protection** (`instance-protected`) went with M8: it guarded the fixed id the packages
  ship, and no fixed id survives the manager's start.

**The re-key** (user, 2026-11-27; `crates/manager/src/manager/rekey_instance.rs`). Every instance whose
id is not a generated one is re-keyed by the manager after it serves (the bus name owned, the pipe
served: the start cannot wait for a stop, the unit being `Type=dbus` with systemd's 90 s start timeout),
after the profile re-key. It is idempotent and runs on a fresh install too: llama.cpp's package ships
`[default]`, which the first start re-keys. Its steps, the `Rekey*` keys that make it resumable and what
it refuses to touch: [DATA-MODEL.md](DATA-MODEL.md#4-migrations), "The instance re-key". Decisions kept
here: the clock and the sleep are injected, so the tests wait for nothing; no ACE is granted or removed
(the folders grant `NT SERVICE\ALL SERVICES` by inheritable entries); the manager never writes the
instance's `applied` record (the folder is the instance account's, so root would follow a planted link),
so a re-keyed instance has no record until its launch: the restart of what was running writes one, and a stopped
one reads no `pendingRestart` (the row's drift is read only while the unit is Active, decision PR); no sweep of units or files named
by ids outside the record (a sweep would turn a lost `instances.ini` into a stopped server), while
Windows' `sync` does delete services the record does not name, at every start whose record names at
least one instance, and `RekeyBoot` restores the start type. Only what was running is restarted, once.

**A lost `instances.ini`** (accepted, 2026-12-03). The engine's reinstall restores the shipped
`[default]` (port 23620), which is re-keyed to a new id. The old ids' pools, profiles, renders and state
folders stay; on Linux their units keep running and stay enabled, with no row. The new instance names
the profile `default`, which a re-keyed pool does not hold, so it does not converge; an instance given
an old port is accepted and fails to bind. Recovery: before the reinstall, put back `instances.ini` or a
section under each old id (the folders and `systemctl list-unit-files 'llama.cpp@*'` name them);
`systemctl disable --now llama.cpp@<id>` for one that is not wanted.

**Restore** of the migration (IP9's script): stop and disable every `llama.cpp@<n>`; put back
`instances.ini.pre-uuid`; move each `state/<n>` back; enable and start what was. On Windows the manager's
sync re-creates the services under the old names. Type-checked only on Windows.

#### Amendment: generated ids for every profile, names as editable fields (user, 2026-11-27): built (UR1 8d8cd020, N1 f63d7e92 to N6 a3e26f02, V1a 05348241 to V4d e66728b4, M7 6a62074e), installed on this node 2026-12-03

**The requirement** (user, 2026-11-27, reversing the coordinator's "names plus a Rename verb", RN).
Every profile kind (server, instance, model) gets a hidden generated id, by the rules of "Amendment:
generated ids" above. Every reference holds the id; the display name is one editable value, so a
rename touches that value and nothing cascades.

**Where the id and the name live**, the id rule, the name rule and what each draw skips:
[DATA-MODEL.md](DATA-MODEL.md#ids-and-names). A profile's shown name is its name key trimmed, else its
id, so a profile whose name key is missing still has a name.

**Invariant: an engine never sees a profile id** (user, 2026-11-27, a firm rule). Profile ids live
only in the manager's own source files and their references: `models.ini`, `instance-profiles.ini`,
`server@<id>.ini`, `instances.ini`, the tag record and `rekey-map.ini`. Every file an engine reads is
rendered with the display names resolved: `models@<id>.ini`, `launch@<id>.ini`, and any file a later
engine loads.
- **The render** writes each model section's header as the model profile's name, and leaves out the
  name keys (`display-name`, `Name`, `ServerProfile`, `InstanceProfile`). The launch argv carries no
  profile id.
- **The test:** every rendered file and every launch argv in the manager's tests holds no substring
  that is a profile id of the fixture.
- **What the rule does not cover, confirmed by the user (2026-11-27):** the *instance* id still names
  the render files themselves (`models@<id>.ini`), the unit, and the state and log paths the launch
  passes (`--slot-save-path .../state/<id>`). Those are names of places, not profile references;
  rendering them by name would make a rename move folders, which the id was introduced to avoid.

**Names.**
- Uniqueness and the text rules: [DATA-MODEL.md](DATA-MODEL.md#ids-and-names), "The name rule".
- **A model profile's name is the model name clients send**, so it keeps the model profile id rule
  (`checks::model_profile_id`: `a-zA-Z0-9.-_`). The render writes each section's header as that name;
  llama-server's router serves a preset under its section name, so a client's `"model": <name>` works.
- A rename of a model profile changes the name it is served under at each instance's next start
  (drift). Outside clients follow by hand.
- **Keeping the old name for a while: not possible in router mode.** The router controls the model
  alias ("some arguments are controlled by router (e.g., host, port, API key, HF repo, model alias)",
  `tools/server/README.md`, presets, llama.cpp v1.0.0). A second section under the old name would load
  the model twice. So the rename answers the instances that serve the model, and the page warns before
  the rename lands.
- A whole-file save keeps the name key on disk whatever the body says, and a copy drops it (N2: the bff
  rebuilds a server file from its fields, and the copies must not copy a name).

**Addressing and showing.**
- The bff addresses every profile by its id in URLs (`/api/profiles/server/{id}`, `.../model/{id}`,
  `.../instance/{id}`, `.../instance/{p}/models/{m}`): an opaque handle, as for instances. Every row
  and page carries `name`. A create takes `name` and answers the new id. A rename is `PUT
  .../{id}/name {name}`, a manager `Set<Kind>ProfileName(As)`, one value written; the list of names is
  `ProfileNames(As)`, rows `(kind, id, name)`, gated as a read of `models.ini`.
- `pai` takes profiles by name, resolved through the lists, and prints names.
- The manager puts names, never ids, into refusal arguments (an id with no section is echoed as given).

**Records that cite a model profile.**
- bench.db's runs store the profile's name and its keys at record time: a historical fact, kept. A
  later rename does not rewrite history.
- Joining runs across a rename needs the id beside the name: a nullable column for new runs, a
  `schema.sql` change in the public database (UR6, recommended, after 2.99.1; not built, and in no
  step of `PLAN.md`).
- The tags record is keyed by the id. The `optimize-preset` skill and the guides cite names, as history.

**macOS** keeps `pai`'s per-user `models.ini`, read by llama-server directly. It has no manager and no
render, so its section names stay the served names.

**The profile re-key (before the instances' re-key, at the same manager start).** The backups, the
models folder fill, the map `rekey-map.ini` and its apply, and how a crash resumes:
[DATA-MODEL.md](DATA-MODEL.md#4-migrations) (step 3, "The fill", "The profile map's apply"). Kept here:
the map is written whole before any rewrite, so a resumed step reads it back and extends it, never
redraws; ids of one kind that differ only in case are all left unmapped (mapping one would rewrite the
other's references; only a hand-edited file holds them); a reader between two writes does not matter,
since it runs under `writing` before any service answers; the render after it keeps the served names
and key sets unchanged.

#### Amendment: UR2, F2c, F3b, F3c, F5 and UL0 resliced (2026-12-02): built and installed 2026-12-03 (M7 6a62074e, M8 860cca19)

This reslice replaced the slices of the two amendments above and F2c to F5 of "One models folder";
their rules stand. Slices N1 to N6, V1 to V4, M1 to M8, D1 and F3b to F5, each in `git log`. **The idea**: an old name is a valid id, so everything that shows names was built
and installed before anything was re-keyed, and the migration was built whole beside it, wired by two
last slices: **M7, the wire of the profiles** (`start_up` runs the backups, the models folder fill, the
map and its apply under `writing`, after `migrate_model` and before the renders; a failure is reported as
a migration failure and skips M8; a second start writes nothing) and **M8, the wire of the instances**
(after serving, the loop over the record's `RekeyFrom` sections first, then its non-generated ids; one
failure is logged and the loop goes on; nothing when M7 failed).

What the code said that the first design did not, kept because each still constrains a change here:
- **The manager's start cannot wait for a stop** (`Type=dbus`, systemd's 90 s start timeout, a stop
  may take two windows of 250 s): the instance re-key runs on a thread after the name is owned, and
  the wait is a poll of `status`.
- **The engine's package recreated a missing `server@default.ini`**: since D1 (dc061d94) it is copied
  only when `instances.ini` is missing, as a pair.
- **An engine package upgrade starts instances by their recorded unit names**: installed in one
  transaction with a re-keying manager, it could start an old id, so llama.cpp's package goes first, on
  its own (the install order of the 2026-12-03 deploy).
- **Windows `sync` runs before `start_up`**: after a crash past the commit it deletes the old service
  and creates the new one with the default start type; `RekeyBoot` restores it.

**Decisions** (closed by the deploy of 2026-12-03): one deploy of the migration, with the user's
go-ahead for the restarts of the running instances; macOS keeps `models_dir`; after M8 a node with
several instances asks `pai` for `--instance` (decided 2026-11-27), so scripts that call `pai server`
with no target stop working there.

### ROCm host memory as GTT (user, 2026-11-24): accepted (user, 2026-11-24), every instance, confirmed under load

**Status**: built (GT1 074b1a51, 2026-11-24).

With `HSA_USERPTR_FOR_PAGED_MEM=0` and `HSA_SVM_FOR_PAGED_MEM=0`, ROCm's paged host memory is driver
GTT (libhsakmt `fmm.c` `fmm_allocate_host_gpu`), so compaction and reclaim no longer evict the process's
GPU queues. Both must be `0`: `HSA_USERPTR_FOR_PAGED_MEM=0` alone falls back to SVM, which reclaim moves
too. **Decision (user, 2026-11-24): both variables on every instance, every backend.**

- **Where: the launch, not the unit.** `pai_core::launch::env_vars` turns server profile keys into
  llama-server's environment, inherited by the router's per-model children, and `launch_command` serves
  both `run-instance` and the macOS spawn. The unit's `Environment=` (llama.cpp's package) was the
  other option: rejected, it is Linux only, needs an engine package release, and could not be turned
  off per instance.
- **Every backend**: the two variables are read only by ROCm's runtime (libhsakmt); CUDA, Vulkan and
  Metal never read them (preference: one rule, no backend detection). Windows: the HIP SDK there does
  not run on libhsakmt/KFD, so no effect is expected (unverified).
- **Turning it off**: the server profile key `RocmHostMemoryGtt` (bool), unset or `true` exporting both
  as `0`, `false` exporting neither. Why a switch: that memory is no longer swappable and GTT is capped
  near half the RAM, so a large pinned host allocation can fail where it used to succeed.
- **Confirmed under load** (Strata, 2026-11-24): 0 KFD evictions from 20:41 to 21:33 through two
  Playwright runs and a cargo build. How to check a running instance: `/proc/<pid>/environ` holds both;
  `/sys/class/kfd/kfd/proc/<pid>/stats_*/evicted_ms` stays flat under load.

### llama.cpp's environment switches: `MoeCacheDirectIo` (`PLAN.md` step 36, user 2026-12-16): built 2026-12-16 (36a and 36b cf299bd3, 36c 145f120d); the check on the GPUs not run

**The requirement** (user, 2026-12-16): an administrator sets llama.cpp's runtime switch
`LLAMA_MOE_CACHE_DIRECT_IO` from the web UI, the first entry of an allowlist: `1` forces direct I/O,
`0` forces mmap, unset lets llama.cpp decide. No arbitrary environment.

**What llama.cpp does** (read in v1.2.0, the clone of the build root):
- `src/llama-moe-cache.cpp` around line 1499 reads it with `getenv` and `atoi` (any non-zero integer is
  on), only when the MoE cache holds unpinned mmapped host experts (`mapped > 0`, so only with the
  model profile's `--moe-cache-mib` above 0). Unset, it picks direct I/O when those experts exceed
  1.2 times the available memory. It logs `direct I/O on|off (LLAMA_MOE_CACHE_DIRECT_IO)` at load, the
  way to check a running instance.
- The reader opens the files with `O_DIRECT` (Linux), `F_NOCACHE` (macOS) or `FILE_FLAG_NO_BUFFERING`
  (Windows), around lines 560 to 600; a failed read logs `direct I/O read failed, reading the experts
  through mmap from now on` (line 792) and falls back. Measured by hand on this node (2026-12-16,
  `llama.cpp@e3c2f44b`, a systemd drop-in removed after): the variable reached llama-server; on ntfs3
  (`/mnt/data`) the first direct read failed and llama.cpp fell back to mmap.
- Its 8 reader threads are a constant (`n_threads = 8`, line 498): not settable without a patch.
- **Scope, from the router** (`tools/server/server-models.cpp`): a child for a model of the preset file
  gets the router's own environment (`base_env`, from `environ`, line 1270); only the router's spawn API
  sets a per-child environment (`spawn_env`), and only for names `is_spawn_env_allowed` passes
  (`LLAMA_CACHE`, the arg table's variables, the `GGML_`/`CUDA_`/`HIP_`... prefixes), which this
  variable is not. A preset key cannot carry it either: it is no option of `common/arg.cpp`, and the
  router refuses an unknown preset key. So the switch is **per llama-server process, that is per
  instance**; per model profile or per Shadow is not possible without a llama.cpp patch.

**Options for where the value lives.**
- (a) **A typed `[Server]` key of the server profile**, `MoeCacheDirectIo` (`true`, `false`, absent),
  exported by `pai_core::launch::env_vars` as `LLAMA_MOE_CACHE_DIRECT_IO=1` or `=0`, absent exporting
  nothing. The pattern of the seven switches already there (`RocblasUseHipblaslt` is the same
  tri-state, `RocmHostMemoryGtt`, `CudaAllreduce`, `CudaDisableGraphs`, `AttnRotDisable`...). The
  allowlist is the closed set of keys `env_vars` reads: a name not in the code cannot reach the
  environment. Costs: one field in `ServerConfig` (read and render, since every server save renders the
  whole file from it), one line in `env_vars`, one value check, one bff field, one form control. Scope:
  every instance whose instance profile names that server profile (the server profile is where
  llama-server's process-level settings already live).
- (b) **A generic `[Environment]` section** in `server@<id>.ini`, keyed by the variable's real name,
  judged against an allowlist of names and values in `pai-core` `checks.rs`. Costs: a map in
  `ServerConfig` and its render, a name-and-value table, a new bff kind and a generic form; a second way
  to set the variables (a)'s keys already export, so the two must be kept from naming the same
  variable. It pays only when many switches with the same shape come; each still needs its wording on
  the page, so the generic form saves little.
- (c) **A key of the instance record** (`instances.ini`) or the instance profile: per instance without
  touching shared profiles, but a new record key, a new verb or a widened one, and the launch reading a
  second file; and it splits llama-server's process settings over two files.
- (d) **The unit's `Environment=`** (the hand test): Linux only, in llama.cpp's package (a unit change
  ships only with an engine install), not per instance. Rejected, as for GT1 above.

**Decision (architect, 2026-12-16): (a)**, the smallest design that reuses the existing write; (b) can
come later if the list grows, and (a)'s keys would then be its first entries.

**The design.**
- **File and key**: `server@<id>.ini` `[Server] MoeCacheDirectIo = true|false`; no line is "llama.cpp
  decides". The render writes the commented hint when absent (`bool_line_or_hint`, as
  `RocblasUseHipblaslt`). `launch@<id>.ini` carries it as every `[Server]` key (the server profile's
  text), so the launch reads it from there.
- **Who writes**: only the manager, through the existing server profile write (right `configure`,
  group `pai`), so **no new verb, no protocol change**. `checks::server_file` refuses a value
  `ini::parse_bool` does not read (`bool_value`, the existing refusal `not-one-of`), as for `RocmHostMemoryGtt`:
  a word the reader drops would leave a file that says one thing and a launch that does another.
- **How it reaches llama-server**: `env_vars` (shared by `launch_command`), so on Linux `run-instance`
  sets it before its exec, on Windows `instance_main` passes it to the child it spawns, and on macOS
  `pai`'s own start does the same; the router's per-model children inherit it. Benchmarks
  (`bench/exec.rs`) and the bench record's `env` (`bench/record.rs`) carry it with no further change.
- **When it takes effect**: at the instance's restart. A save re-renders `launch@<id>.ini`, and a
  running instance shows pending restart ("Convergence"); nothing restarts on its own.
- **The bff**: one entry in `server.rs` `FIELDS`, kind `Bool` (`true`, `false`, `null`), as
  `RocmHostMemoryGtt`; both server document routes carry it. No new route. As built (coordinator
  decision, 2026-12-16): the design first said kind `Tri` (`"on"`, `"off"`, `null`), as
  `RocblasUseHipblaslt`; the bool is the shape the other boolean switches of the document already have,
  and `null` stays the unset state (the read answers `null` for a missing or unreadable line, a save of
  `null` writes no line, a non-boolean is the route's `server-malformed`).
- **The web UI** (facts for the designer's brief, wording theirs): one three-way control, Default / On /
  Off, on the server profile form. What the page must say: it applies to MoE models with the MoE cache
  on (`moe-cache-mib` above 0) whose experts are read from the model file; Default lets llama.cpp choose
  (direct I/O when those experts do not fit in about the free memory); On helps only on a filesystem
  that supports direct reads (on one that does not, ntfs3 measured here, llama.cpp falls back to mmap
  and says so in the log); it applies to every instance that uses this server profile, at its next
  restart.
- **The CLI**: nothing required (the user asked for the web UI). `pai server set` has a flag per
  switch (`--rocm-host-memory-gtt`); a `--moe-cache-direct-io` flag can come in the core slice if the
  coordinator wants parity (preference: leave it out until asked).

**Trust boundaries.** None new: the value crosses bff to manager inside the server profile write, as
today, authorized `configure`. The key is a closed tri-state, `parse_bool` takes exactly `true` or
`false`, and the export is a fixed name and `1`/`0`, so no caller text reaches the environment. What a
`pai` member can do with it: make one instance's MoE loads slower (mmap or a failing direct read); no
file, account or privilege changes.

**What it keeps, moves, removes.** Keeps the server profile write, the render, the convergence and the
launch as they are; adds one key; removes nothing. `LLAMA_MOE_CACHE_IN_GRAPH` (named in `PLAN.md`)
waits: the same four touch points when asked, with its own semantics (unset is on where eligible, `0`
keeps the host lookup).

**Slices (each test first).**
1. **36a core**: `ServerConfig.moe_cache_direct_io: Option<bool>`, read from `MoeCacheDirectIo`,
   rendered (line or hint); `env_vars` exports `1`/`0`, nothing when absent; `checks::server_file`
   refuses a non-bool. Pins: the round trip of the three states; `env_vars` per state; the instance
   launch (`instance_command`, from a `launch@` file) carries the variable; `MoeCacheDirectIo = yes`
   refused with `not-one-of` (`bool_value`).
2. **36b bff**: the `FIELDS` entry. Pins: the read answers `true`, `false`, `null`; a save of `true`
   writes `MoeCacheDirectIo = true` through the manager, `null` writes no line; a non-boolean is the
   route's existing `Bool` refusal (built as a bool, not the `Tri` words first designed: "The bff"
   above).
3. **36c web UI**: the designer's brief, then the control. Pins: the brief's states.
4. **36d docs**: `fe/briefs/api-contract.md`, `crates/bff/README.md` (the server document's keys),
   `crates/README.md` (the server file's keys).

Done when the four are closed and deployed, and on this node an instance whose server profile says
`MoeCacheDirectIo = false` logs `direct I/O off (LLAMA_MOE_CACHE_DIRECT_IO)` after its restart (a check
on the GPUs: the user's go-ahead).

## ROCm instances load models with `load-mode = none` (GT5, accepted 2026-11-25): built (GT5a f545865f, GT5b ecab98bf, GT5c 0501b748, 2026-11-25)

Why (the GT4 measurement): on the R9700s an mmapped model's weights are pinned by ROCclr and registered
as SVM ranges whatever GT1's variables say (722 MiB for a 0.6B Q8_0 embedder), and compaction and
reclaim evict them (about 1.5 s per GPU per hour). With `load-mode = none` the same embedder registered
147 MiB and had 0 ms of evictions over 3 h. The user's decision (2026-11-25): `none` is the default on
ROCm, changeable per model profile, plus a guide (the R9700 guide).

- **What is ROCm** (Linux only; Windows unchanged): the instance's server profile `Devices` names a
  device whose backend is `rocm` (`devices::backend_of`), or leaves `Devices` unset (every card) and the
  engine's installed backends (`versions::installed`) hold `rocm`. `Devices = none` (CPU) or a list of
  only Vulkan or CUDA devices is not ROCm. Rejected: the engine's `--list-devices` probe, which would
  spawn the engine at every render for an answer the two files already give.
- **Where**: the manager's render of `models@<id>.ini`, the one place that knows the instance. For a
  ROCm instance whose pool `[*]` carries no `load-mode`, the render's `[*]` carries `load-mode = none`.
  The pool is never written. An explicit value wins by llama-server's own precedence (a model section
  over `[*]`), and the launch passes no `--load-mode`. Rejected: an env `LLAMA_ARG_LOAD_MODE` or a router
  flag (a command line beats every preset value, so the per-profile choice would be lost); writing the
  key into the pool (the pages would show a value nobody chose, and a profile moved to a Vulkan
  instance would keep it). Every served-file write re-renders, so a change of `Devices` takes effect at
  the instance's next start.
- **The trade-off**: with `none` the weights are read into anonymous memory, not the page cache, so
  tensors kept on the CPU (`n-cpu-moe`, `override-tensor` to `CPU`) are no longer shared or dropped
  under pressure, and the load reads the whole file. Applied on every ROCm instance anyway: the
  evictions stall every model, and the profile that wants `mmap` sets it. Rejected: applying it only
  when every weight is on the GPU (the render would have to judge the tensor rules).
- **What the pages show**: the pool's value; an unset `load-mode` is shown with a hint saying it means
  `none` on a ROCm instance on Linux and `auto` elsewhere (static wording, no API field).

## An instance is started once its router answers (RS, accepted 2026-11-25): built (RS1 5008f522, RS2 1dd413da and 1f6c483a, RS3 179529da, 2026-11-25)

Why (the owner's requirement, relayed by the strata-framework agent): Strata runs as its own system
unit and sizes its expert cache on the VRAM free at its start, so it must start after the instances
are up. `llama.cpp@.service` is `Type=exec`: the start job ends as soon as `pai-manager run-instance`
has exec'd llama-server, before the router listens. The unit's main process is llama-server, and
`save-slots`, the unit's `ExecStop=`, reads the port from `$MAINPID`'s cmdline; whatever signals
readiness must leave both alone.

**The user's decisions (2026-11-25):**
- **Shape: `Type=exec` kept, plus `ExecStartPost={MANAGER_EXE} wait-ready %i`.** The start job ends
  only when that command exits, and `After=` waits for it ("the execution of ExecStartPost= is taken
  into account for the purpose of Before=/After= ordering constraints", systemd.service(5),
  https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html). The main PID,
  `save-slots`, signals and `Restart=` stay; the manager's `Start` is unchanged; the unit reads
  `activating` meanwhile. Rejected: `Type=notify` with the manager as the parent (the main PID
  changes, `save-slots` and signal forwarding rebuilt), a poller forked before the exec, a llama-server
  patch.
- **Ready = the router answers `GET /health` with 200**, not the load-on-startup models loaded. The
  trade-off accepted: Strata may start 6 to 30 s before the embedder holds its VRAM, in exchange for a
  check that needs no preset parse and no model states (`tools/server/README.md` "GET /health",
  llama.cpp v1.0.0). `wait-ready` reads the port from `$MAINPID`'s cmdline (`--port`, else llama-server's
  default `server_cfg::DEFAULT_PORT`) and the address from `--host`, loopback for `0.0.0.0` or `::`
  (an instance bound to one LAN address does not answer on `127.0.0.1`), and polls every 2 s.
- **Deadline 10 min, then the start fails**: `wait-ready` exits non-zero, systemd marks the start failed
  and runs `ExecStopPost=` only, skipping `ExecStop=` (same page). The trade-off accepted: a start slowed
  past 10 min by disk contention fails. A non-zero exit is not abnormal, so `Restart=on-abnormal` does
  not restart it; `TimeoutStartSec=11min` is the backstop (a systemd timeout would be abnormal and
  restart a slow load, so the command's own deadline comes first).
- **No `-` prefix, so the package must not pair a new unit with an old manager** (an old `pai-manager`
  answers `wait-ready` with its usage text: every start would fail). The llama.cpp packages keep not
  requiring the framework (the unit's `ConditionFileIsExecutable=` skips it with no manager), and carry
  `Breaks: private-ai-framework-core (<< V)` on the `.deb` and `Conflicts: private-ai-framework-core <
  V` on the `.rpm`, V the framework's workspace version (`xtask/src/common/version.rs` `framework()`)
  (Debian Policy 7.4, https://www.debian.org/doc/debian-policy/ch-relationships.html; RPM dependencies,
  https://rpm-software-management.github.io/rpm/manual/dependencies.html). A new manager with an old
  unit simply never runs `wait-ready`.
- An automatic restart runs `ExecStartPost=` again, so units ordered after it wait again.
- **Windows: unchanged.** The SCM has no `After=` between Strata and an instance, and no consumer asks
  for it.

**`llama.cpp.target`: one name for every instance** (the owner's second request, 2026-11-25; `After=`
takes no globs). Strata orders `After=llama.cpp.target` with no `Wants=`; at boot the target is reached
once every enabled instance's `wait-ready` has exited. Ordering holds between two jobs of one
transaction whoever pulled them in (systemd.unit(5) `Before=`/`After=`,
https://www.freedesktop.org/software/systemd/man/latest/systemd.unit.html), so the target only has to
be in the boot transaction and ordered after the instances.
- **Chosen (T0): ordering only.** `llama.cpp@.service` carries `Before=llama.cpp.target`, its `[Install]
  WantedBy=multi-user.target` unchanged; `llama.cpp.target` ships in llama.cpp's package, static (no
  `[Install]`), pulled in by a `multi-user.target.wants/llama.cpp.target` link the package ships under
  `/usr/lib/systemd/system/`, so no enable step and no state. The manager's `SetBootEnabled` and
  `BootEnabled` keep acting on the instance unit, and the enabled instances' links stay valid.
- Rejected (T1): `[Install] WantedBy=llama.cpp.target`, so the target pulls the instances in. It moves
  every enabled instance's link (the upgrade re-enables each, the removal scripts change) and the target
  needs enabling; nobody asks for starting through the target.
- **No `PartOf=`**: stopping or restarting the target must not stop the instances, which the manager
  starts and stops one by one.
- What the target does not give: an instance started by hand after boot is not waited for by a unit
  already started, and a disabled instance is not in the boot transaction. Both as asked.

## Instance profiles (user, 2026-11-26): accepted (user, 2026-11-26), the recommendations

**Built** (2.99.1): IP1 to IP9 and CP1 to CP3, 2026-11-27 to 29 (IP1 9ba6c80a, IP2 e48bbf79, IP3a
e4b91a9d, IP3b 23319732, IP3c c058302e, IP4a fabf4070 to IP4f 3a378163, IP5 0d855368, IP6a c1a0500d to
IP6f de3f9d3f, IP7a faa032ed to IP7f 1724495d, IP7b fdf09dc8, IP8 c828957d and 84e3ccf7, IP9 c4b55d03,
CP1 87d45932, CP2 1724495d, CP3 67b52e46). Migrated and installed on this Linux node 2026-11-29; on
Windows only in CI.

The request (user, relayed 2026-11-26, for 2.99.1):
- An **instance profile** is one server profile plus a list of model profiles. Its page adds existing
  model profiles with a + and removes them with a minus.
- An instance is assigned one instance profile, so the same bundle can go onto several instances, on
  several nodes later.
- The Models list loses its on/off switches and becomes a plain list, and the model profile page
  loses its switch.

The user accepted the recommendation on all six questions on 2026-11-26 (reference; the pool file;
P1; O; backups plus a documented restore; the migrated instance profile `default`).

### The model it replaced

Before 2.99.1 an instance's section of `instances.ini` named `ServerProfile = <s>`; `assignments.ini`
held one key per model profile per instance (`on`, `off`, `inherit`, `*` for the pool), cut by
`assign::render` into `models@<id>.ini`; the pool was two files, `models.ini` (switched on) and
`models.ini.disabled`; one server profile per instance per node (`ServerProfileInUse`). All of it is
retired: `assignments.ini` and `models.ini.disabled` survive only as the migration's input and as files
the manager refuses to write; the association verbs `SetModelProfile(As)` and `SetServerProfile(As)` and
their routes were retired by IP4f (3a378163).

### Options

**Where the instance profile lives.**

| Option | Cost | Risk |
| --- | --- | --- |
| **A. A pool file `instance-profiles.ini`**, one section per instance profile; `instances.ini` names it with `InstanceProfile = <p>` | One new `ConfigFile` kind, written only by manager methods under the `writing` lock. The migration is a re-key of `assignments.ini` plus one line | Every profile shares one file: no per-profile revision, but every edit is a method under the lock, so none is needed |
| B. One file per profile, `instance-profile@<p>.ini` (like `server@<s>.ini`) | A directory scan and per-file CRUD. The director copies one file | More file names in the engine folder; a new file kind with its own path rule and ACL; nothing that A lacks for one node |
| C. A section in an existing file: `assignments.ini` re-keyed by profile, with the server profile as a key | No new file | `ServerProfile` is a valid model profile id, so the key namespaces collide; the file's name then lies |

**What an instance holds: a reference or a copy.**

| Option | Cost | Risk |
| --- | --- | --- |
| **R. Reference**: `instances.ini` names the instance profile, and every read resolves through it (`paths::instance_server_profile`; the render reads the profile's entries) | One resolution function changes; a save of a profile re-renders every instance that uses it | A save reaches every instance using the profile at its next start; in-use rules for three kinds of profile |
| T. Template: applying an instance profile copies its server profile name and model list into the instance's own record | Almost no change to the instance side | Edits do not propagate: the reuse the user asks for becomes "apply again" on each instance; two sources of truth after the first edit |

### Invariants (for A + R)

1. **An instance always has exactly one instance profile** (user, 2026-11-26). Creating an instance
   takes one; the manager refuses to clear it. A record naming none or an unknown one, written by
   hand, cannot start.
2. An instance profile names exactly one server profile and zero or more model profiles. A start with
   none is refused (`instance-no-model-profiles`, 409).
3. **Ports: two instances sharing a profile on one node.** The user's lead (2026-11-26): "the port
   could perhaps be auto-assigned". Clients outside the framework (Strata, opencode's provider entry)
   name an instance's port in their own files, so **a client needs a port that stays the same across
   restarts**; `wait-ready` and `save-slots` read `--port` from the launch's argv, so they follow
   whatever the launch passes; `check_binding` compares only the instances' own addresses and cannot
   see a foreign listener.

   | Option | Cost | Risk |
   | --- | --- | --- |
   | **P1. The address moves to the instance record**: `Hostname` and `Port` in the instance's section of `instances.ini`, out of the server profile. At create the manager proposes the lowest free port; the administrator may change it. The record is the one truth | The migration moves `Hostname` and `Port` into the record; launch, `binding`, `check_address` and `AddressInUse` read the record; a new `SetInstanceAddress(As)` | A server profile no longer says where it listens, so the director picks the port per node at deploy (which it must do anyway). A foreign listener that starts later on the same port is still unseen |
   | P2. Auto-pick only when the profile leaves `Port` unset, recorded at create | No page change for profiles that set a port | Two sources for the port and a rule for which wins; a profile with a port is still exclusive on its node |
   | P3. A free port picked at every start | Nothing recorded | Strata and opencode lose the instance at every restart. Rejected |

   **Decided: P1** (user, 2026-11-26). The address is a property of the instance on its node. It
   removes the exclusivity rule for profiles: any number of instances on one node may share an
   instance profile or a server profile, and `AddressInUse` is judged on the records alone. It gives
   the director the per-node port it needs. (Server profiles still carry `Hostname` and `Port` as the
   fallback for a section with neither; the address amendments below build on that.) The engines'
   port range and the proposal's start are in "Default TCP ports"; the bind choice in "Bind addresses
   as a choice, and a dynamic port".
4. **A save of a profile that running instances use** takes effect only at each instance's next
   start (user, 2026-11-26: they must be restarted).

   | Option | Cost | Risk |
   | --- | --- | --- |
   | M. The manager restarts each running affected instance itself, as part of the save | No new page action | A save becomes a disruptive act that also needs `control`. It cuts in-flight requests and reloads models (minutes), on every instance at once. A partial failure leaves some restarted and some not, after a write that already landed |
   | **O. The answer lists the affected running instances; the page offers "Restart" for them** | The save answers `running: [ids]`; the page's offer calls the existing Restart per instance | An administrator who dismisses the offer runs the old settings until the next restart; the offer says so |

   **Decided: O** (user, 2026-11-26). The administrator chooses when to cut the traffic, and the save
   stays a `configure` write with no service action. How a node that no longer fits is reported is
   "Convergence" below.
5. Deletable: a **model profile** when no instance profile lists it (409 `model-profile-assigned`); a
   **server profile** when no instance profile names it; an **instance profile** when no instance names
   it (409 `instance-profile-in-use`); an **instance** by its own rule, its instance profile kept for
   reuse.
6. The pool is one file, `models.ini`. A created model profile lands in it listed in no instance
   profile, so it renders nowhere. macOS keeps its own per-user files and `pai`'s switch over them,
   with no instances.

### Migration and rollback

- **Upgrade from 2.99.0 files** (`pai_core::migrate_model`, run by the manager at start, before the
  renders, idempotent):
  1. Back up `instances.ini`, `assignments.ini`, `models.ini` and `models.ini.disabled` as
     `<name>.2.99.0`, once.
  2. For each instance without `InstanceProfile`, write an instance profile with the instance's own id;
     its server profile is the instance's, its entries the ids that instance's render held (which
     covers `inherit`, `*` and `off` exactly).
  3. Write `InstanceProfile = <id>` into the instance's section and drop `ServerProfile`; copy the
     server profile's effective `Hostname` and `Port` into the section.
  4. Append `models.ini.disabled`'s sections to `models.ini`, after the switched-on ones (the render
     order is the pool order).
  5. Remove `assignments.ini` and `models.ini.disabled`; the manager deletes a stray `assignments.ini`
     once every instance names an instance profile, and refuses a `WriteFile` of either.
  - The order keeps every crash point consistent: steps 2 and 3 resolve through the new profile with
    the same ids, and a twin left between 4 and 5 renders the first copy, which has the same bytes.
  - The check it was built to: every rendered section parses to the same key and value set as before,
    in the same section order (byte identity cannot hold once placement keys move: the amendment).
- **Downgrade.** A 2.99.0 manager would find no `ServerProfile` and no `assignments.ini`. Chosen: the
  backups of step 1 plus one documented restore (stop the instances, copy each `<name>.2.99.0` back,
  remove `instance-profiles.ini` and every `launch@<id>.ini`, install the previous framework `.deb`s,
  start the instances; the `.deb` allows a downgrade, the framework's MSI refuses one). Rejected:
  keeping `ServerProfile` and `assignments.ini` as mirrors, two sources of truth to keep in step.
- **The shipped defaults and the pair rule** (IP8, a data-loss trap found 2026-11-28). llama.cpp's
  packages ship `server@default.ini`, `models.ini`, `instances.ini` (`[default] InstanceProfile =
  default`, `Hostname`, `Port`) and `instance-profiles.ini` (`[default] ServerProfile = default`, no
  entries), and no `assignments.ini`. The postinst and the MSI copy `instances.ini` and
  `instance-profiles.ini` **only together, only when `instances.ini` is missing**: copying the pool
  alone onto an unmigrated tree would hand the migration a written `[default]` with no entries, which
  it would keep while stripping the moved keys from `models.ini`, losing `default`'s placement.
  `server@default.ini` and `models.ini` keep their copy-when-missing.
- **The MSI repair** (CI run 46247199213, decided 2026-11-29). A repair reinstalls an installed
  component whose key file is missing, so `msiexec /f` restores a deleted `instance-profiles.ini`
  beside a standing record. `msidbComponentAttributesTransitive` is rejected: on a reinstall whose
  condition turned False it removes the component, deleting the live pool on every repair after the
  first install (Component table, https://learn.microsoft.com/en-us/windows/win32/msi/component-table;
  https://learn.microsoft.com/en-us/windows/win32/msi/using-transitive-components). Accepted instead: a
  restored `[default]` beside a migrated record is harmless, and the trap is closed in the migration on
  every OS: `migrate_model` recomputes a written profile that has **no entries** while the record
  section of the same id still has no `InstanceProfile`, and keeps every other written profile.

### The director (step 14), not built

An instance profile is the unit the director deploys. "Profile P on node N as instance X" means:
- copy `server@<s>.ini`, the model sections P lists, P's section and its entries, and the model files
  (through the model store);
- then `CreateInstance(X, P)` on N.

Ids are unique per node only (8 random hex digits, checked on the node): the director qualifies them
by node (`node/id`) and never assumes they are global; it addresses a profile by the name it carries
when it copies one to another node. The pool file copies as sections (`[<p>]` and every `[<p>/*]`,
adjacent).

### Decision (user, 2026-11-26)

A + R + P1 + O:
- **Storage and reference.** The pool file `instance-profiles.ini` in the engine's config folder,
  written only by manager methods under the `writing` lock (its shape: the amendment's S1). Each
  instance's section of `instances.ini` holds `InstanceProfile = <p>`, its address and `Label`.
  `paths::instance_server_profile` resolves through the instance profile.
- **What goes.** `assignments.ini`, `models.ini.disabled`, the switch, the association methods and
  routes.
- **The migration** follows "Migration and rollback", with backups and a documented restore.
- **The restart** is offered by the page.

### Amendment: placement and memory per model inside the instance profile (user, 2026-11-26): accepted (user, 2026-11-26)

The user's extension (relayed 2026-11-26): layer distribution, split type and tensor assignment are set
per model inside the instance profile, because an instance profile depends on the hardware it runs on.
They leave the model profiles, which become hardware-independent. Built with the slices above.

**The decisions (user, 2026-11-26).** K2: the memory-sized keys move with placement. Unassigned
models' placement goes to a migration-made instance profile `unassigned`. The relaxed migration check
is accepted: the same keys and values per model, in the same section order. (A decision to hide
`pai-config`'s placement controls was superseded the same day by the GUI's removal: "Removing
pai-config".)

**The key split** (`checks::PLACEMENT_KEYS` and `checks::MODEL_PROFILE_STAY_KEYS`, their union tested
to be the whole key set; a key added later is classed in the same commit as its control). A key moves
when it says where the weights go or is sized by the memory of the hardware.
- **Moves to the entry `[<p>/<m>]`:**
  - placement: `device`, `split-mode`, `tensor-split`, `main-gpu`, `override-tensor`, `n-gpu-layers`,
    `n-cpu-moe`, `n-cpu-ffn`, `moe-cache-mib`, `op-offload`, `repack`, `no-host`, `lazy-mode`,
    `load-mode`, `fit`, `fit-ctx`, `fit-target`, `device-draft`, `n-gpu-layers-draft`,
    `mmproj-device`, `mmproj-offload`;
  - memory-sized: `ctx-size`, `parallel`, `kv-unified`, `kv-unified-per-slot`, `batch-size`,
    `ubatch-size`, `cache-type-k`, `cache-type-v`, `flash-attn`, `cache-ram`, `ctx-checkpoints`,
    `checkpoint-min-step`, `spec-draft-n-ubatch`, `spec-draft-type-k`, `spec-draft-type-v`;
  - `load-on-startup`: which models an instance preloads is a decision of that deployment, judged
    against its server profile's `ModelsMax` (`load-on-startup-over-max`). The architect's call, not
    stated by the user; it follows their rule.
- **Stays in the model profile:** the file and the assets (`model`, `hf-repo`, `hf-file`, `mmproj`,
  `model-draft`); sampling (`temp`, `top-k`, `top-p`, `min-p`, `repeat-penalty`, `presence-penalty`,
  `backend-sampling`, `n-predict`); behaviour: chat and reasoning (`jinja`, `chat-template-kwargs`,
  `prefill-assistant`, `reasoning*`), embeddings (`embeddings`, `pooling`), `cache-reuse` (a reuse
  chunk, not a size), vision (`image-min-tokens`, `image-max-tokens`: they size the vision buffer too,
  but set what the model sees), speculation (`spec-type`, `spec-draft-n-max`, `spec-draft-n-min`,
  `spec-draft-p-min`, every `spec-ngram-*`).

**File shape.**
- **S1 (decided): sections in `instance-profiles.ini`**, `[<p>]` with `ServerProfile`, and one
  `[<p>/<m>]` section per model entry holding that model's moved keys. The id rules of both kinds
  exclude `/`. Membership is the presence of the entry section, empty when the model has no
  placement; the sections are the list, in their order (one truth, no `Models` key). The director
  copies `[<p>]` and every `[<p>/*]` together.
- S2: a second pool, `placements.ini`. Two files to keep in step on every create, delete and copy, for
  nothing S1 lacks. Rejected.
- S3: inline lists in `[<p>]`. Unreadable and unparseable by the INI reader. Rejected.

**The render.** For each entry `[<p>/<m>]`, the section of `models@<id>.ini` is the model profile's
section from `models.ini` (bytes kept) followed by the entry's key lines. A `models.ini` write carrying
a moved key is refused (`model-profile-placement-key [key]`), so no precedence rule is needed. GT5's
ROCm `load-mode` default stays a render rule for an entry that leaves it unset. llama-server reads a
section as a set of keys (`tools/server/README.md`, presets), so moving keys changes nothing it reads.

**The migration of the keys** (part of `migrate_model`): for each migrated instance profile and each
model its render held, that model's moved keys go from its `models.ini` section into `[<p>/<m>]`; a
model held by two renders gets them in both entries. A model no render held:
- (a) drop its keys, kept only in the backup: rejected, it loses tuned presets;
- **(b, decided)** collect them in a migration-made instance profile `unassigned` (`ServerProfile =
  default`, the only server profile they could have been set against; `pai_core::migrate_model::UNASSIGNED`),
  created only when such a model exists, deletable when no instance names it;
- (c) keep them in `models.ini`: breaks the placement-key refusal. Rejected.

**The checks.**
- The device bound (`model-profile-device-outside`) is local: an entry's device keys against its own
  profile's server profile `Devices`; a server switch of the profile re-checks every entry.
- The memory check judges renders (`check_render_memory`, one of `pair_fit`'s checks in the render
  pass), reading the entry's placement with the model profile's size keys.
- The `n-cpu-moe` range and the tensor-rule checks run on the entry write.
- The model-info read stays on the model profile (the model file's facts); the entry page reads
  `GET /api/profiles/model/{m}/model-info`.

**Beyond the core.** Benchmark sweeps of a moved key write and restore the entry of the instance
profile the instance runs, through `SetInstanceProfileModel` (IP7b), and the `optimize-preset` skill
tunes an entry, not a model profile section.

**The manager's verbs** (each with its `As` form, one action record): `InstanceProfiles`,
`GetInstanceProfile`, `CreateInstanceProfile(p, server)`, `DeleteInstanceProfile(p)`,
`SetInstanceProfileServer(p, s)`, `AddInstanceProfileModel(p, m)` (replaced by `AddInstanceProfileShadow`, step 31, "Shadows" below), `RemoveInstanceProfileModel(p, m)`,
`SetInstanceProfileModel(p, m, values, revision)` (the entry belongs to the profile: no instance
argument), `SetInstanceProfile(instance, p)`, `SetInstanceAddress(instance, host, port)`,
`CreateInstance(engine, id, instanceProfile)` answering the proposed port, and the copies
`CopyServerProfile(engine, from, profile)` and `CopyInstanceProfile(from, profile)` (CP, below). Every
write that re-renders answers `Affected {running, not_converged}` (bus `a{sv}`, the pipe's object).
The guards are in "Commands and their manager methods" below and in "Unattended clients" (`tune`).

**IP4: the route contract** (settled 2026-11-28, architect; the user asleep, the coordinator taking
the recommended options; the source `fe/briefs/api-contract.md` copies).

**Rules every route keeps.**
- Behind the session: 401 `session-required`, 403 `session-not-administrator`, the manager's `As`
  refusal ending the session; 503 `client-unavailable` before the call was handed over, 504
  `client-timeout` after.
- **Wire keys are brief 26's.** The bff maps the manager's names in one small table:
  `instance-profile-bad-id` to 422 `invalid-instance-profile-id` (field `id`),
  `InstanceProfileExists` to 409 `instance-profile-name-taken` (field `id`), `NoInstanceProfile` to
  404 (on a path) or 422 (in a body) `no-instance-profile-named`, `NoServerProfile` to 422
  `no-server-profile-named` (field `server`), `InstanceProfileInUse` to 409
  `instance-profile-in-use [instance]`. Every other keyed refusal keeps the manager's key and args
  (422 for a value rule, 409 for a conflict). Why: one table in the bff is cheaper than renaming
  strings in the web UI.
- **Every write that re-renders answers `{running: [<instance id>…], notConverged: [{instance, key,
  args}…]}`**, the model and server profile saves included; a reader tests `running.length` (an empty
  array is truthy in JavaScript).
- Revisions: only the entry save carries one on the wire, a SHA-256 hex of the profile's own sections
  (`[<p>]` and its `[<p>/*]`); the bff compares it and hands the pool text it read to the manager,
  which compares it under `writing` (409 `stale-revision`). Every other instance profile and instance
  write acts at once with no wire revision; the bff passes the text it has just read, so the manager's
  compare guards only its own read-to-write window (last writer wins on one value).

**Instance profiles.**
- `GET /api/profiles/instance`: `{rows: [{id, server, models: [<model id>…], usedBy: [<instance
  id>…]}]}`, pool order.
- `POST /api/profiles/instance` `{id, server}` (or `{id, from}`, CP): 201 `{id}`; 422
  `invalid-instance-profile-id`, 409 `instance-profile-name-taken`, 422 `no-server-profile-named`.
- `GET /api/profiles/instance/{p}`: `{id, server, models: [{id, keys: <count>}], usedBy, revision}`;
  404 `no-instance-profile-named`, parsed by the bff from `GetInstanceProfile`'s pool text.
- `DELETE /api/profiles/instance/{p}`: 204; 409 `instance-profile-in-use [instance]`, 404.
- `PUT /api/profiles/instance/{p}/server` `{server}`: the affected answer; 404, 422
  `no-server-profile-named`. A card the switch takes away is no refusal: the instances it no longer
  fits are in `notConverged`.
- `POST /api/profiles/instance/{p}/models` `{model}` adds an entry: 201 with the affected answer; 404,
  422 `no-model-profile-named` (field `model`), 409 `instance-profile-model-listed` (since step 31 the add
  makes a Shadow and the 409 is gone: "Shadows" below). `PUT
  .../models/{m}` `{values, revision}` only saves an entry: 200 `{revision, running, notConverged}`;
  404 `no-instance-profile-model`, 422 `model-profile-stay-key [key]` and the value rules, 409
  `stale-revision`, 422 `model-profiles-malformed` with no revision. Why the split: a create and a
  replace are different acts with different refusals, and a PUT that creates would need a revision
  the add does not. (The add's optional copy of another entry's settings: "Copy another model entry's
  settings when adding a model".)
- `DELETE .../models/{m}`: the affected answer; 404 `no-instance-profile-model`.
- `GET .../models/{m}`: `{profile, server, model, values: {<key>: <value>…}, revision}`, file order.

**Instances.**
- `GET /api/instances` rows carry `instanceProfile`, `hostname` (null when the record sets none),
  `converged`, `reason` (`{key, args}` or null) and `pendingRestart`, the last three from
  `InstanceStates()`.
- `PUT /api/instances/{id}/profile` `{instanceProfile}`: the affected answer; 404, 422
  `no-instance-profile-named`, and the address refusals of the amendment below.
- `PUT /api/instances/{id}/address` `{hostname, port}` (`hostname` null clears the key, absent keeps
  it): the affected answer; 422 `invalid-port`, 422 `invalid-hostname`, 409 `address-in-use
  [instance]`. (Its bind body: "Bind addresses as a choice, and a dynamic port".)
- `POST /api/instances` `{engine, id, instanceProfile}`: 201 `{id, port}`; 409 `instance-exists`, 422
  `no-instance-profile-named`, 503 `no-free-port`. A body still carrying `serverProfile` is refused,
  never read as an instance profile.

**Model profiles.** Both reads carry `usedBy` (the instance profiles listing the model, matched
case-insensitively as the manager's `model-profile-assigned` is); `DELETE` is 409
`model-profile-assigned [profile, "<a>, <b>"]`; `PUT` with a moved key is 422
`model-profile-placement-key [key]`, field. `GET|PUT /api/instances/{id}/server` stays.

**Commands and their manager methods.** `pai` runs as the user and calls the plain methods (never the
`As` forms, which only the bff's account may call), guarded by polkit: `configure` (a `pai` member,
with their password, kept a while) for the profile and instance writes (`CreateInstanceProfile`,
`DeleteInstanceProfile`, `SetInstanceProfileServer`, `SetInstanceProfile`, `SetInstanceAddress`), and,
since AU1 ("Unattended clients" below), `tune` (`Action::Tune`) for the instance profile reads
(`InstanceProfiles`, `GetInstanceProfile`) and the per-model entry writes
(`Add|Remove|SetInstanceProfileModel`, and step 17's `AddInstanceProfileModelFrom`; since step 31 the two adds are
`AddInstanceProfileShadow`, the same right).
- `pai instance-profile list|show|create <p> --server <s>|delete|server|add|remove`, and `create <p>
  --from <q>` (CP).
- `pai instance-profile placement <p> <m> key=value… [key=]`: reads the entry from
  `GetInstanceProfile`'s pool text, applies the changes (`key=` removes a key) and sends the whole
  entry with that text as the revision; a `stale-revision` is reported, never retried silently.
- `pai instance list` (id, label, instance profile, address, not converged with its reason, pending
  restart), `pai instance profile <id> <p>`, `pai instance address <id> [--host <h> | --clear-host]
  [--port <n>]`. The revision each needs is the text `pai` has just read, as the bff does.
- Every write that re-renders prints its `running` instances (with the restart command) and its
  `notConverged` rows with their reasons, in `cli.toml`'s strings.
- **Retired under the manager:** `model-profile enable|disable` (nothing to switch), `server set
  --host|--port` (the address is the instance's) and their `server show` lines. macOS keeps the
  per-user files and these commands; the new commands answer there that they need the manager.
- **A refused read is an error, never the defaults** (IP7a, the download bug of 2026-11-28): under the
  manager the server profile is read through the instance's record, and a refused read (`control`
  outside the active session, say over SSH) stops `model-profile download` and `delete
  --delete-files` with the manager's refusal instead of writing under the instance default.
- **The download writes the stay keys only** (IP7c); `--instance-profile <p>` also adds the entry and
  saves the fit's placement into it, else the placement is printed as advice.
- **`pai config import`** (IP7f) appends a user's `presets.ini.disabled` (the earlier install's
  per-user name) to the manager's `models.ini`, moved keys stripped into the `unassigned` entry as the
  migration does, and never writes `models.ini.disabled`. Completion marker (architect, 2026-11-29):
  `settings.ini` `[Settings] ImportedDisabled = <sha256 of presets.ini followed by
  presets.ini.disabled>`, written only after the pool and every entry landed; the import is offered
  while it differs. On a re-offered run a listed entry that already holds keys is left alone and a
  listed empty one gets its keys, so edits survive and a half-done run recovers. Rejected: re-offering
  on a missing entry (overwrites edits) and a manager verb (more than a one-time import needs).

**CP: create a server or instance profile as a copy** (user, 2026-11-27; brief 26 section 12).
- **Options.** (a) The bff reads the source and creates the copy: two calls, not atomic, and a server
  profile's `OpencodeApiKey` passes through the bff. **(b, chosen) Manager verbs that copy under the
  `writing` lock**: one action record, atomic, the secret never leaves the manager.
- `CopyServerProfile(engine, from, profile)` copies `server@<from>.ini` byte for byte;
  `CopyInstanceProfile(from, profile)` copies `[<from>]` and every `[<from>/<m>]` in order (`configure`,
  `As` forms). Refusals: the target's id and existence as the creates answer them, and
  `NoServerProfile` or `NoInstanceProfile` for the source. No instance uses the copy, so nothing
  renders. (Which entries a copy carries: "The instance profile copy carries the chosen model
  profiles".)
- Routes: `POST /api/profiles/server` `{engine, id, from}`; `POST /api/profiles/instance` `{id, from}`;
  `from` with `server` is 422 `instance-profile-bad-source`; a missing source 422
  `no-server-profile-named` or `no-instance-profile-named`, field `from`.

### Convergence: idempotent apply, drift and the last good render (user, 2026-11-27): accepted (user, 2026-11-27)

Built: IP3c (c058302e, 2026-11-28), its states on both transports and the bff's rows with IP4.

**The requirement** (user, 2026-11-27). Applying a profile to an instance is idempotent. When a
model profile or a server profile that an instance profile uses changes, every node that uses that
instance profile checks the conditions and applies the deltas to reach the final state. The user
chose:
1. Re-render at once on every node; the same profiles in always give the same files out. A running
   instance shows **pending restart** (drift), and the page, or later the director, offers Restart.
   Nothing restarts on its own.
2. A node where the changed profile no longer fits (GPUs or memory fail the checks) refuses the new
   render, keeps running the **last applied** one, and reports the instance **not converged** with
   the check's reason. The save still lands where it fits.

llama-server reads `models@<id>.ini` only at its start or on an explicit `GET /models?reload=1`
(`tools/server/README.md`, "GET /models", llama.cpp v1.0.0), so a re-render changes nothing in a
running instance until it restarts.

**The design.**
- **Two checks, two outcomes.**
  - *Intrinsic* checks judge the profile alone: the section rule, ids, key types and ranges, the
    tensor-rule syntax, the placement-key refusal, and the model files present on the node (a missing
    file is a fact of the whole node, so every instance would refuse alike; it becomes a fit check
    per node with the director, step 14). They refuse the save.
  - *Fit* checks judge one instance on this node: the memory estimate, `ModelsMax` against the
    render's `load-on-startup` count (each instance has its own server profile), the entry's devices
    against the server profile's `Devices`, the address. They do not refuse the save; they decide,
    per instance, whether its new render is written.
- **The rendered pair is the last good state.** Each instance has two rendered files: `models@<id>.ini`
  and **`launch@<id>.ini`**, the server profile's text with the instance's address (and its bind),
  which the launch reads in place of resolving `server@<s>.ini` (`launch::instance_command`, falling
  back to the resolution before the first render). After any write, `render_all_locked` builds both
  texts for every instance:
  - Fit passes: both are written (unchanged text left alone).
  - Fit fails: neither is written. The pair on disk stays the last good one, and the instance is
    **not converged** with the first failing check's keyed refusal.
  - Same inputs, same pair: the render is a pure function of the profiles.
  - Fit is judged against the instance's pair **on disk**, not against the sources as the write found
    them; otherwise the next unrelated save would write a non-fitting pair and drop the instance from
    `notConverged`.
- **Not converged is derived, not stored.** It lives in the manager's memory, recomputed at its start
  (which renders every instance) and at every write. A file would only add a second truth.
- **Drift (pending restart) is derived too.** `pai-manager run-instance` writes the SHA-256 of the
  pair it launches with into the instance's state folder (`.../state/<id>/applied`), which the
  instance's account can write and the manager can read (Linux before the exec; Windows the parent).
  `pendingRestart`: the instance is running (its unit Active) and the hash of the pair on disk differs from
  `applied`. A change reverted before a restart shows no drift; boot starts by systemd or the SCM need no
  manager bookkeeping. A running instance with no `applied` record reads `pendingRestart` and is never in a
  save's `running`. A stopped instance never reads it, whatever its files say: its next start applies the pair
  on disk anyway, so "needs a restart" would be false (decision PR, 2026-12-17, below).
- **Decision PR: the row's drift only while running, both engines** (13c follow-up, 2026-12-17; `GeneralLLM`, stopped,
  listed "(needs a restart)" by `pai instance list`). Until then the row's drift was the file compare alone, asked of no
  unit (IP3c review 4), so a stopped instance whose files moved, or that never recorded `applied`, read pending. Options:
  (a) gate in the manager's row: `pending_restart` = unit Active and the file drift, one rule for every reader (the bus's
  `InstanceStates`, the pipe's `ListInstances`, so `pai`, the bff's rows); costs one unit-state read per row per list,
  the read every other drift consumer already makes (`drift_running`, `strata_running_touched`, the gateway's
  `UnitState::Active` gate), and for a stopped Strata row it saves the gather; a unit state that does not read answers no
  drift (fail soft, as a gather miss). (b) keep the file fact and reword it as "the files moved since the last launch",
  each reader gating on state: `pai` would need a state call per row and two texts, and every new reader the same gate.
  **Chosen: (a)**; the file compare `Manager::pending_restart` and Strata's `strata_pending_restart` stay ungated for
  the gateway and the save answers, which gate themselves. No security effect: a unit's state is not secret (any local
  user reads it from systemd or the SCM). Slice **PR1** (test first): `Manager::instances()` sets the llama.cpp row's
  `pending_restart` to `status(LlamaCpp, id) == Active && self.pending_restart(id)` and the Strata row's to
  `status(Strata, id) == Active && strata_pending_restart(..)`, the status first. Done when a stopped llama.cpp
  instance whose pair moved and a stopped Strata instance whose inputs moved each read `pendingRestart` false in
  `instances()`, the same instances running read true.
- **The states on the wire.** The bus's `Instances` row keeps its signature; a sibling method
  `InstanceStates()` answers `{id, converged, reason, pendingRestart}` per instance, as the pipe's
  `ListInstances` does. It has no `As` form: answered to any caller, as `Instances` is, and reads only
  files and each instance's unit state (decision PR). A manager without the method reads as all converged in the client (a skew of one deploy, no
  security effect).
- **The save's answer.** Every save that can re-render answers `{running, notConverged}`: `running`
  the affected instances that are up and now drift, `notConverged` the affected ones that kept their
  last good pair. The manager computes both, not the bff. A save asks the service state only of the
  instances whose pair drifts; a save whose pair bytes do not change asks none; a label is metadata,
  its write renders and asks nothing.
- Accepted at the re-review (2026-11-28): a `ModelsMax` change that leaves an instance over its cap is
  saved, and that instance is reported not converged as `load-on-startup-over-max` (args: count, cap,
  instance).
- **The page.** The instance rows show a "Pending restart" mark with the existing Restart, and a "Not
  converged" mark with the reason's text and a link to the instance profile; a save's status lists
  both sets. Wording is the designer's (briefs 16, 26 and the Overview's).
- **Later, not now.** A model-only change could apply without a restart through `GET
  /models?reload=1`, which unloads only the changed running models. It is one more apply mode to test;
  it waits for a need.

### Amendment: the instance profile switch judges the address it leaves (architect, 2026-12-09): built 2026-12-09 and 10 (IA1 dc2c1936, IA2 1cf75dc6, `Manager::judge_switch`)

**Why.** The instance's address is its server profile's with the record's `Hostname` and `Port` over it
(`launch::with_record_address`), and a switch changes only the server profile. Every section a verb
writes carries `Port`, and the port rules are host-blind (one port per engine, `port_taken_by_engine`,
"Uniqueness"; the components' ports whatever the address, `component_port_taken`, "Default TCP
ports"), so through the verbs a switch moves at most the host and no clash is reachable. It is
reachable from a section with no `Port` (left by the IP migration when the old profile named neither
key, or by a hand edit): the switch would land the instance on another instance's, the web UI's or the
gateway's port unchecked, and when the second listener is the bff at its next restart the web UI is
gone with no page to say why. The new host was not resolved either.

| Option | Cost | Risk |
| --- | --- | --- |
| **A. The switch judges the address the instance would have after it (chosen)** | About fifteen lines over helpers that exist; no new key, no transport or bff change | A clash already on disk from a hand edit refuses a switch that did not cause it; the address write is the way out, and the instance could not start there anyway |
| B. Write the invariant ("the record's `Port` is the instance's port") and drop the rows from the docs | Docs only | The Port-less shape stays unchecked; any later change that writes a section without `Port` reopens the hole silently |

**The rule.** After its own checks (`NoInstance`, `NoInstanceProfile`, `Changed`), `set_instance_profile`
builds the config the instance would launch with (the server profile the new instance profile names,
the record's address over it). A profile naming no server profile, or one whose file cannot be read,
is judged on nothing (its launch refuses it). Then, in the address write's order: `binding` (a host
that does not resolve is `UnresolvableHost`), `component_port_taken`, `check_binding` with the
instance itself out, `port_taken_by_engine`. Every refusal is the existing `ManagerError`, nothing
written; the bff answers as on the address route: 409 `address-in-use [instance]`, 409
`bff-port-in-use`, 409 `gateway-port-in-use`, 422 `invalid-hostname [host]`. `SetInstanceProfileServer`
judges every instance whose section names the profile the same way, siblings by their address on disk,
before the write (IA2).

### Amendment: a default address for an instance (user, 2026-12-10): superseded the same day by "Bind addresses as a choice, and a dynamic port" below, never built

The user asked for a "default" checkbox on an instance's bind address: ticked, host 127.0.0.1 and a port
the manager draws from the node's engine port pool (`[Node] EnginePorts`); unticked, the instance's own
host and port. The design (a per-instance `DefaultAddress = true` flag in `instances.ini` with
`Hostname = 127.0.0.1`, a verb `SetInstanceAddressDefault`, slices DA1 to DA5; the user answered (a) to
its three questions on 2026-12-10: per instance, a new instance ticked, a tick keeping a free pool port)
was replaced before any slice was built: the address became a choice from a list (`Bind = localhost`
covers both loopbacks) and the flag became `DynamicPort`. What it settled and the successor kept:
- **The port rule**: drawn when ticked and at a create, then kept; the current port kept when inside
  the range and held by no other instance or component, else the lowest free port of the range; never
  at a start (systemd and the SCM start enabled instances at boot without asking the manager, the
  gateway and every client read the record's port, and a port that moved at each start would break
  saved URLs and move the launch digest every boot); `no-free-port` with nothing written when the range
  is full; a range that moves leaves kept ports alone.
- **A new verb, not a field on `SetInstanceAddress`**: the pipe parser ignores unknown JSON fields, so
  an older manager would run the new write as an explicit one.
- Rejected then and still: the flag as an instance profile key (several instances share a profile, so
  the port is per instance anyway, and a profile switch would move addresses), and "no flag, a section
  with no address" (that shape already means "the server profile's bind").
- The literal loopback rather than the name `localhost`, which may resolve to `::1` first (RFC 6761
  section 6.3, https://www.rfc-editor.org/rfc/rfc6761#section-6.3): the successor resolves `localhost`
  itself to both literals.

## Bind addresses as a choice, and a dynamic port (user, 2026-12-10, `PLAN.md` step 13f "the bind address as a list"): built 2026-12-11 and 12 (BL1 5e690979 to BL5u b46560ac, BL3d 9312de23, BL5n 91b0caba, BL6 66a to 66c, BL8a 5fc04c4f, BL8b); BL7 (optional, later) and the BL4d leftovers in `PLAN.md` not built

**Amended by GQ2 (user, 2026-12-11):** the gateway's address leaves Settings > Network for Settings > Gateway, where one Save writes it with the gateway's four limits as the one setting `gateway` ("Waiting for a place" under the gateway); `gateway.listen` stays as a write and a row, its `{bind, port}` form going through the same path. Settings > Network keeps the Web UI and the instances' ports.

The user asked (2026-12-10) that the address the gateway, the web UI and each instance listen on become a choice from a list:
**all interfaces** (`[::]`), **one or more interfaces by name** (`eno1`, `wlan0`), so one service may listen on several, or
**localhost**, meaning both `::1` and `127.0.0.1`. The same day the user added a separate port field beside the address with a
**Dynamic port** checkbox: ticked, the manager draws the port from the engines' pool and keeps it; unticked, the typed port.
This section supersedes the "Amendment: a default address for an instance" above (not built): its port rule stays, its
`Hostname = 127.0.0.1` and its single `DefaultAddress` flag go (decision 6 below).

### As built (BL8a, read at b46560ac)

Where BL1 to BL5u differ from the text below, this list says which one is the decision; the text below is amended to match.

1. **Code is the decision: the name check** (`pai_core::bind::parse`). Members are trimmed (the canonical text writes `, `
   between them; a trimmed name cannot carry a space into the INI line). Only the literal `lo` is refused as a loopback
   interface (`bind-loopback-interface`): it is the only loopback name on Linux, decided in the grammar with no interface list;
   Windows' loopback pseudo-interface, if named, resolves to the loopback addresses localhost gives, so it adds no reach
   (accepted, never run on a real machine). `=` is refused besides `,`, `;`, `#` and control characters.
2. **Code is the decision: the row's `dynamicPort`** reads the stored `DynamicPort` flag alone. Requiring "and the port lies in
   the current range" would show every dynamic instance as explicit after the administrator moves `[Node] EnginePorts`, hiding a
   flag that is still stored and would act at the next save. A save with Dynamic ticked of an instance whose port is outside the
   range draws a new port; the page shows it at once (the read-back).
3. **Design is the decision: the launcher's 30 s wait on Windows** runs inside `instance_main`, after the service registers,
   reporting `SERVICE_START_PENDING` while it waits (BL3d, type-checked): a process must call `StartServiceCtrlDispatcher`
   "within 30 seconds" of starting (https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-startservicectrldispatchera).
   On Linux the wait is in `run-instance` before its exec.
4. **Design is the decision: the first-install `bff.ini`.** The packages write `Bind = localhost` and `Port = 23601` (BL8b), so a
   fresh node does not depend on the conversion at the manager's start (the bff unit is not ordered after the manager). An upgraded
   node's earlier `Listen` is still converted at the manager's start. `bff.ini` is no dpkg conffile (postinst writes it), so the
   conffile reason that keeps `gateway.ini`'s shipped `Listen` does not apply.
5. **Design is the decision: `pai node show`** prints each listen setting's bind, port and urls (BL5n).
6. **The protocol.** Every BL method and row is in PROTOCOL 10 (tag 2.99.4 has 8; 9 and 10 were unshipped together).

### What exists (read at 4e79dd21)

The facts the design rests on (llama.cpp v1.1.1, the clone this node builds):
- **llama-server already binds a list.** `--host` takes "IP addresses to listen on, comma-separated, or UNIX socket paths ending
  in .sock; with multiple TCP addresses, :: binds IPv6 only" (`common/arg.cpp` 3339-3353). `server-http.cpp` gives each host its own
  `httplib::Server`, sets `IPV6_V6ONLY` on every one when there are two or more TCP hosts (lines 213-233), and refuses `--port 0` with
  several; one bind that fails stops them all (lines 625-657). With ONE host, cpp-httplib sets `IPV6_V6ONLY` to `false` explicitly
  (`vendor/cpp-httplib/httplib.cpp` 2688), so `--host ::` alone is dual stack whatever the OS default. **So no patch and no socket
  proxy is needed.** Given the name `localhost`, llama-server binds the first address that works: one loopback, not both.
- **Rust's std and tokio set no `IPV6_V6ONLY`**, so `[::]` follows the OS default: dual stack on Linux while
  `net.ipv6.bindv6only = 0` (ipv6(7)), IPv6 only on Windows ("By default, an IPv6 socket created on Windows Vista and later only
  operates over the IPv6 protocol", https://learn.microsoft.com/en-us/windows/win32/winsock/dual-stack-sockets).
- **`getifaddrs` needs netlink.** `if-addrs` calls `getifaddrs`, which glibc answers over a netlink socket; measured on this node
  2026-12-10: under `RestrictAddressFamilies="AF_UNIX AF_INET AF_INET6"` `hostname -I` fails "Address family not supported by
  protocol", with `AF_NETLINK` added it prints the addresses. `if-addrs` lists addresses, not interfaces (an interface with no
  address is absent); on Windows its `name` is the adapter's `FriendlyName` and `adapter_name` its GUID.
- **Ports are unique per node**: an engine's port belongs to one instance whatever the host (`port_taken_by_engine`), and a
  component's port is no instance's and not the other component's (NS4 rule 4). Address collisions therefore matter only against
  foreign processes, which the component probe (NS4 rule 5) and the instance's own bind meet.
- **`network-online.target` promises no address on a given interface** (https://systemd.io/NETWORK_ONLINE/): on this node it was
  reached 15 s before `enp19s0` had its address (2026-12-07).

### (1) How each service listens on several addresses

| Option | Cost | Risk |
| --- | --- | --- |
| **A. Resolve the choice to IP literals, one socket per address (chosen)**. The bff and the gateway open the sockets themselves (`socket2`, then `tokio::net::TcpListener::from_std`); an instance gets `--host <ip>,<ip>` from its launcher | One resolver and one socket opener in `pai-core`, used by all three; llama-server untouched; the same on Linux and Windows | An address that appears after the bind is not served until the service rebinds: the bff and the gateway re-resolve (2), an instance only at its next start |
| B. `SO_BINDTODEVICE` on one wildcard socket per interface | Follows DHCP changes by itself; unprivileged since Linux 5.7 (kernel commit c427bfec18f2); a local connect to the interface's own address was accepted (measured 2026-12-10) | Linux only (Windows has no equivalent for a listener), so two code paths; llama-server would need a patch carried at every release; a recreated interface (USB NIC) gets a new index and the socket goes deaf until restarted |
| C. A socket proxy in front of each instance | llama-server binds loopback only | A second hop on every token stream, a process holding every instance's public ports, its own failure modes; pointless since llama-server binds a list |

Option B stays possible later for the bff and the gateway alone if re-resolving proves too slow; nothing in A blocks it.

**The three choices, resolved** (`pai_core::bind::resolve(bind, interfaces) -> Vec<IpAddr>`, pure over the list it is given):
- **all**: one socket on `[::]:<port>` with `IPV6_V6ONLY` set to 0 explicitly, so it is dual stack on Linux whatever `bindv6only`
  says and on Windows. Where IPv6 is off, `0.0.0.0:<port>`. An instance gets `--host ::`.
- **localhost**: `127.0.0.1` and `::1`, each its own socket, `::1` with `IPV6_V6ONLY` 1; `::1` left out when the loopback interface
  has no IPv6 address, so a node without IPv6 does not fail every start. An instance gets `--host 127.0.0.1,::1` (or `127.0.0.1`),
  literals, never the name. llama-server's own tool guard counts both as loopback (`server.cpp` 265).
- **interfaces**: every IPv4 address and every IPv6 address that is not link-local (a link-local needs a zone in every URL and is not
  routable) of each named interface, in the order named, each its own socket with `IPV6_V6ONLY` 1. The literal `lo` is refused:
  localhost is the one way to say loopback ("As built" 1).
- **localhost with interfaces** (decision 2 (a)): the union, no duplicates. `all` never combines with anything (overlap is
  undefined in llama-server and `EADDRINUSE` in ours).
- **Never a fallback to the wildcard.** A choice that resolves to no address listens on nothing (the bff and the gateway) or does
  not start (an instance): fails closed.

### (2) What "by interface name" means at run time

- **Resolved by each listener, from the kernel's list at that moment.** The manager stores names; nothing stores an interface's
  addresses.
- **The bff and the gateway follow the interface.** At start they resolve and bind; then every **10 s** (a choice, not measured)
  they resolve again when the choice names an interface, bind a new address, and close the socket of an address that is gone. An
  interface that disappears closes its sockets and the service keeps running on what is left, possibly nothing, with one log line
  when the set becomes empty and one when it is not any more. A bind that fails on a new address is a log line, retried at the next
  tick. Requests in flight on other sockets are untouched. `all` and `localhost` are not re-resolved.
- **A start with no address** (the boot race of 2026-12-07): the bff and the gateway start, listen on what exists, and pick the
  address up within 10 s, so the bff unit needs no `After=network-online.target`, which systemd advises servers not to wait for
  (https://systemd.io/NETWORK_ONLINE/).
- **Instances bind at their start only.** The launcher resolves the instance's choice and passes the literals. It waits for an
  address up to **30 s** (polled each second; "As built" 3) when the choice names an interface and none has one yet, then starts
  with what exists, and exits with one journal line naming the interfaces when there is still nothing (the unit's
  `Restart=on-abnormal` does not retry a clean error exit: the instance is `failed`, shown on its page). The unit keeps
  `After=network-online.target`.
- **An instance does not follow a later change.** llama-server cannot rebind, and a restart unloads its models and drops every
  conversation's cache: the manager restarts nothing on its own (decision 4 (a)). An address gone is a dead socket, a new one is
  not served until its next start. **BL7** (later, not built) makes the row say so: the manager compares the `--host` of the
  running process's argv with today's resolution, and the row gains `bindMoved`.
- **Windows** (never run on a real machine): the same code; `if-addrs` reads `GetAdaptersAddresses`, the name is the adapter's
  friendly name (decision 7 (a)), the dual-stack socket needs the explicit `IPV6_V6ONLY` 0. The SCM has no `network-online`
  equivalent, which the 10 s re-resolve and the launcher's 30 s wait cover. The gateway has no Windows package until GW8.
- **Linux units**: the bff's and the gateway's `RestrictAddressFamilies=` include `AF_NETLINK`, so `getifaddrs` works. The dump is
  what any local user may read; changing the network through a route socket needs `CAP_NET_ADMIN`, which both units drop
  (`CapabilityBoundingSet=` empty): netlink(7) states the privilege only for multicast groups and `NLM_F_ATOMIC`
  (https://man7.org/linux/man-pages/man7/netlink.7.html), so the rule for changes is unverified on a man page. The instance template
  restricts no family.

### (3) How the setting is stored and written

**One grammar, `pai_core::bind`.** A bind value is `all`, or a comma list of members, each `localhost` or an interface name; written
canonically as `all`, `localhost`, `eno1, wlan0`, `localhost, eno1`. Its check, `checks::bind_value`, used by the manager for all
three services so the CLI and the web are judged alike:
- grammar: non-empty, members distinct, `all` alone (`bind-invalid`);
- a name: 1 to 15 bytes on Linux (`IFNAMSIZ` is 16 with the NUL, netdevice(7)), up to 256 characters on Windows; no `,`, `;`, `#`,
  `=` or control character, each member trimmed (`bind-invalid`): a name is written into an INI line and must not forge one;
- the loopback interface `lo` named (`bind-loopback-interface`);
- a name the machine does not have now (`bind-interface-unknown`), EXCEPT a name the stored value already holds: an unplugged USB
  NIC must not block a port change;
- **the choice resolves to no address now** (`bind-no-address`): saving the web UI onto an interface with no address would cut the
  administrator off, and an instance would not start.

**The port is a field of its own**, the same rules as before (components: 1024 to 65535, outside `[Node] EnginePorts`, not the other
component's, not an instance's; instances: `checks::PORT`, `port_taken_by_engine`, `component_port_taken`).

**Files.**

| File, section | Keys | Earlier key | Upgrade |
| --- | --- | --- | --- |
| `bff.ini` `[Bff]` | `Bind`, `Port` | `Listen = ip:port` | Converted by the manager at its start (decision 1 (b)); `Listen` read while there is no `Bind`. A `Bind` without `Port` takes `Listen`'s port, else `DEFAULT_LISTEN`'s (8590, NS5's rule that an upgrade moves nothing) |
| `gateway.ini` `[Gateway]` | `Bind`, `Port` | `Listen` | The same, default port 23600. The shipped text keeps `Listen = 127.0.0.1:23600` (a dpkg conffile the manager rewrites: changing it would make dpkg ask on every node where a save happened); the first save converts it |
| `instances.ini` `[<id>]` | `Bind`, `DynamicPort = true` (beside the real `Port`) | `Hostname` (record or server profile) | A section without `Bind` runs `Hostname` as before (P1); writing `Bind` removes the section's `Hostname`, and `SetInstanceAddress` (the explicit host, kept for scripts) removes `Bind` and `DynamicPort` |

- **Launch.** `launch@<id>.ini` gains a `Bind = <canonical value>` line (a `ServerConfig` field rendered only into launch files,
  never into a server profile); the convergence digest moves when the choice or the port moves, never when an interface's address
  does. The launcher turns `Bind` into the `--host` literals at start (2).
- **Dynamic port, instances only** (decision 5 (a)): the pool `[Node] EnginePorts` is the engines', and a web UI or a gateway whose
  port can move breaks every bookmark and client. The rule is the address default's (above), unchanged. The row reads `dynamicPort`
  from the flag alone ("As built" 2). Unticking keeps the port and writes no launch byte.
- **No "default" checkbox** (decision 6): "default" is the pair a new instance is created with, `Bind = localhost` plus
  `DynamicPort = true`.

**Manager verbs** (all guarded by `configure`: polkit `org.privateai.manager.configure` for `pai` members, the `pai` token on
Windows, `As` for the bff vouching for a current `pai` member; one `record_action` each; under `writing`):
- **`NodeInterfaces()`**, no `As`, no right (as `NodeSettings`): `[{name, up, loopback, addresses: [{ip, scope}]}]`, `scope` one of
  `loopback`, `link-local`, `private` (RFC 1918, `fc00::/7`), `public` (any other unicast). Read by the manager: names from
  `if_nameindex` on Linux (interfaces without an address included), addresses from `if-addrs`; on Windows `if-addrs` alone. The
  manager is the reader because it is the judge of `bind-interface-unknown`: the list the page offers and the list the check reads
  are one.
- **`SetNodeSetting(As)`** for `web.listen` and `gateway.listen`: the value is either the literal `ip:port` (writes `Listen` and
  removes `Bind`/`Port`: the way back the moved panel prints) or a JSON object `{"bind": "<canonical>", "port": <n>}` (a value
  starting with `{`). `expected` is the setting's `revision` from `NodeSettings`: the section's `Bind`, `Port` and `Listen` lines as
  they stand. The probe (NS4 rule 5) binds every resolved address, `IPV6_V6ONLY` as the service will. Restart effects:
  `web.listen` restarts the bff after the 2 s grace (NS5), `gateway.listen` is a `try-restart`.
- **`NodeSettings()`** rows for the two listen settings carry `bind` (canonical, or `null` for an earlier `Listen`), `port`,
  `legacy` (the `Listen` literal, or `null`), `revision` and `urls`.
- **`SetInstanceBind(instance, bind, port, dynamic, revision)`** and its `As` form, answering `Affected`: `NoInstance`, re-key,
  `Changed`, `bind_value`, the port by the dynamic rule or as typed, `component_port_taken`, `check_binding` with itself out (on the
  resolved addresses), then `Bind`, `Port`, `DynamicPort` set or removed, `Hostname` removed, `write_record`. A new verb, not fields
  on `SetInstanceAddress` (unknown JSON fields are ignored by an older pipe parser). The create with no address writes
  `Bind = localhost`, a drawn `Port`, `DynamicPort = true`; a create naming a host or port stays explicit.
- **`Instances` rows** append `bind` (canonical or empty), `dynamic_port`, `urls` (bus: at the row's end; pipe: fields, absent read
  as empty or false).
- **`check_binding`** and `binding` judge a `Bind` on its current resolution (all as both unspecified addresses); `Hostname` as before.

**bff routes** (session, `Host`, `Origin` and `Sec-Fetch-Site` guards):
- `GET /api/node/interfaces`, from `NodeInterfaces` (5 s, the read bound).
- `PUT /api/settings/{web.listen|gateway.listen}` takes `{value: {bind, port} | "ip:port", expected}` (200 `{url}` when the web UI
  moves, 204 when nothing changed).
- `PUT /api/instances/{id}/address` takes a third body `{bind, port, dynamicPort}` (`port` absent or null when `dynamicPort`),
  mapped to `SetInstanceBind`; `{hostname, port}` unchanged; a body mixing the shapes is 400 `address-malformed` with the manager
  not called. 200 `{running, notConverged, bind, port}`, the last two read back after the write. 503 `no-free-port`, 422
  `engine-ports-invalid` and the `bind-*` keys. `GET /api/instances` rows carry `bind`, `dynamicPort`, `urls`.

**`pai`**: `pai node set web-listen|gateway-listen --bind <all|localhost|names> --port <n>` beside the literal form; `pai node show`
prints the bind and the urls; `pai instance address <I> --bind <...> (--port <n> | --dynamic-port)`, `--bind` in conflict with
`--host`/`--clear-host`; `pai node interfaces` lists `NodeInterfaces`.

### (4) What the links and the gateway's backends use

One rule, `pai_core::bind::urls(bind, port, interfaces)`, computed by the manager on today's resolution and by the bff and `pai` where
they compute one:
- `all`: `http://127.0.0.1:<port>/` for a client on the machine; the page's own host name with the port for a browser elsewhere;
- `localhost` (alone or with interfaces): `http://127.0.0.1:<port>/` first;
- interfaces: each address, IPv4 first, IPv6 bracketed, in the order named.
- **The gateway's backend** for an instance is the first url's host: 127.0.0.1 for `all` (the dual-stack `::` socket accepts IPv4)
  and for `localhost`, else the first IPv4 of the first interface, else its first IPv6. Re-read at each `GatewayConfig` (5 s), so it
  follows the interface; an instance still bound to an old address fails its probe and is down until restarted. No address: no row.
- **The bff's moved link** (`moved_url`): `all` as the wildcard rule; `localhost` as the loopback (the fe warning a remote browser);
  interfaces: the request's `Host` when it is a literal among the new addresses, else the first url. `pai web` opens the first url.
  Settings > Gateway's Client base URL shows the first url, or for `all` the page-host rule.

### (5) Security

- **Trust boundaries**: unchanged. Browser to bff (session and guards), bff to manager as the signed-in `pai` member (`As`,
  `configure`), `pai` over D-Bus or the pipe (polkit with the user's own password, `auth_self_keep`; the Windows `pai` token). The
  bff and the gateway gain no write: they only read the interface list for their own binds.
- **Who may bind a service to the network**: only `configure`, the group `pai`. The choice adds no reach over typing `0.0.0.0`; it
  only names interfaces. A stolen session can move the web UI or an instance onto a public interface: the same power it had with a
  literal.
- **What the page says** (designer's wording, architecture's constraint): every choice other than localhost carries the line that
  the service is reachable from the network over plain HTTP; when the choice includes an address of scope `public`, or is `all` on
  a machine that has one, the save asks for a confirmation naming the public address (decision 3 (a), consistent with the user's
  acceptance of plain HTTP on the LAN, 2026-11-17). `public` is the address's class, not reachability (the manager cannot know a
  NAT or a firewall), and the text says so.
- **Caller text**: an interface name is checked for control characters, `,`, `;`, `#` and `=` before it is written, must exist on
  the machine, and is never passed to a shell or to llama-server: the engine receives IP literals the manager's own resolution
  produced, so no getaddrinfo of caller text. An instance with server tools on and no API key on a non-loopback bind is refused by
  llama-server itself at start (`server.cpp` 265-271); the manager adds no second rule (preference: one place).
- **Fails closed**: a refusal writes nothing and restarts nothing; a choice that resolves to nothing listens on nothing, never on
  the wildcard; an unknown name is refused at save and resolves to nothing at run time; a failed `getifaddrs` is "no address",
  logged.
- **`AF_NETLINK`** on two hardened units: route dumps for an account with no capability (section (2)).

### Not changed

The drawn views (no component, account, port or route group: a property of existing listeners); server profiles' `Hostname` and
`Port` (the fallback for a section with neither `Bind` nor `Hostname`, IA1 and IA2's subject); the engines' range and its verb; the
gateway's relay, keys and pull.

### Slices

Built: BL1 (`pai-core`: grammar, resolution, sockets, 5e690979), BL2 (the manager's interfaces and listen settings), BL3 and BL3b
(an instance's bind and dynamic port, the launcher), BL3d (the Windows launcher's wait, 9312de23, type-checked), BL4 (the bff and
the gateway listen on the set, `AF_NETLINK`), BL5 to BL5u (the bff routes and `pai`, b46560ac), BL5n (`pai node show`, 91b0caba),
BL6 (the web UI, brief 66), BL8a (5fc04c4f) and BL8b (the first-install `bff.ini`), all 2026-12-11 and 12. Open: **BL7** (later,
not needed now: `bindMoved`), the BL4d leftovers listed in `PLAN.md`, and CI's Windows run of the bff on `localhost` (reads it on
`127.0.0.1` and `[::1]`); moving this node's bff off its address needs the user's go-ahead.

### Decisions for the user (answered 2026-12-10: 1 (b), 2 to 5 (a), 6 a list default with no checkbox, 7 (a))

The user chose: (1) the manager converts the earlier single addresses at its first start; (2) localhost may be combined with interfaces; (3) a public address is warned and confirmed; (4) nothing restarts when an instance's interface moves; (5) Dynamic port is for instances only; (6) no "default" checkbox at all, since the address is now a list: a new instance starts with localhost selected in the list and the port checkbox, labelled "Dynamic", ticked; (7) Windows identifies an interface by its friendly name.

1. **The earlier single addresses after the upgrade.** (a) Kept and honoured as they are, shown as the earlier address until an
   administrator picks a choice (an upgrade moves nothing); (b) converted by the manager at its first start: `127.0.0.1` to
   localhost (adds `::1`), `0.0.0.0` and `[::]` to all (adds IPv6 reach on IPv4-only setups), another literal to the interface
   holding it.
2. **localhost together with interfaces.** (a) Allowed (`localhost, eno1`): keeps SSH tunnels and on-machine clients on loopback
   while the LAN reaches the interface; (b) strictly one of the three.
3. **A public address.** (a) Warn and confirm; (b) refuse a public address for the web UI (its sign-in over plain HTTP).
4. **An instance's interface changes address while it runs.** (a) Nothing restarts; it keeps what it bound and BL7 later says
   so; (b) the manager restarts an instance whose interface's addresses changed (unloads its models).
5. **Dynamic port's reach.** (a) Instances only; (b) also the web UI and the gateway, which would need a pool of their own.
6. **The "default" checkbox.** (a) Replaced: the address choice and Dynamic port are two controls, a new instance created with
   localhost and Dynamic port ticked; (b) a single "default" box kept, setting both at once.
7. **Windows interface identity.** (a) The adapter's friendly name, as shown (a rename reads as an unknown interface); (b) the
   adapter GUID stored, the friendly name shown.

## Removing pai-config (user, 2026-11-26/27): accepted (user, 2026-11-27); built 2026-11-29 (GR1 ef5866ec to GR7c 2b16f6c8), GR4 and GR5 verified by the Windows and macOS CI runs, green 2026-11-29 (Windows run 46252362064, macOS run 46244584794)

The requirement (user, relayed 2026-11-26, narrowed 2026-11-27): the native GUI `pai-config` is
deprecated and removed from every OS in 2.99.1. macOS keeps only `pai`, which runs llama-server itself
over per-user files.

### What exists

- `crates/config` and Slint are out of the workspace; every crate's source map and conventions live in
  `crates/README.md`. The GUI's strings file and `Reader::Gui` are gone; every reader fills `cli.toml`.
- No `-config` package on any OS. Linux `-core` carries `Conflicts:` and `Replaces:` (deb) and
  `Obsoletes:` (rpm) on `private-ai-framework-config`, so the package manager removes it (Debian Policy
  7.4 and 7.6, https://www.debian.org/doc/debian-policy/ch-relationships.html; RPM dependencies,
  https://rpm-software-management.github.io/rpm/manual/dependencies.html). Windows: MajorUpgrade
  removes the previous version's files first, so the MSI simply carries no `pai-config.exe`. The macOS
  `.pkg` set has no `-config` receipt.
- `resources/llama.ico` is generated by xtask (`resources/generate-llama-ico.mjs`) for both MSIs.

### Decisions (user, 2026-11-27)

The user accepted the removal and answered the three questions: `pai` removes the stale start-at-login
entries it can see; the Windows Start Menu opens the web UI at the bff's configured address; the user
starts the Windows and macOS CI runs.

- **The Start Menu shortcut** targets `pai.exe web` (`Show="minimized"`, so the console never covers
  the desktop). The MSI does not learn the address: an address read at install (an `IniFileSearch` of
  `bff.ini`) goes stale when an administrator changes it, and a wildcard host is no address a browser
  should open. `pai web` reads the framework's `bff.ini` at each click and opens its first url
  ("Bind addresses as a choice, and a dynamic port" (4)) with the system's handler (`ShellExecuteW` on
  Windows, `xdg-open` on Linux), so the same command serves Linux too.
- **What `pai-app` keeps**: what `pai` reads; everything only the GUI read went. On macOS `pai` keeps its
  own llama-server path untouched.
- **Start-at-login entries left behind**: at each start `pai` removes the running user's
  `~/.config/autostart/org.privateai.Config.desktop` (under `$XDG_CONFIG_HOME` when set) on Linux and
  the HKCU Run value `org.privateai.Config` on Windows, each only when it names `pai-config` (or this
  program's exe beside the retired `gui` command: `crates/cli/src/login.rs`). A missing entry or a
  failed removal is silent and never stops the command. Other users' entries stay until they run
  `pai`.

### Sketch: the manager and the bff on macOS (Proposed, not accepted; no slices in the release order)

A placeholder, nothing scheduled. `PLAN.md` now asks for a different first step (user, 2026-11-29: the
bff on macOS as a launchd service beside a manager-less backend, with an app bundle running `pai web`;
the architect designs the identity and the files the bff reads where no manager owns them). The sketch
of a full manager stays for later:
- **Instances**: one launchd job per instance, written by the manager
  (`/Library/LaunchDaemons/org.privateai.llama.<id>.plist`, `UserName _privateai`, `pai-manager
  run-instance <id>`), behind a `ServiceControl` over `launchctl`. `Stop` saves the slots itself,
  since launchd has no `ExecStop`.
- **Daemons**: `org.privateai.manager` (root at first) and `org.privateai.bff` (`_paibff`).
- **Paths**: `/Library/Application Support/llama.cpp/config/` for the engine,
  `/Library/Application Support/private-ai/` for the framework and the models, and
  `/Library/Logs/llama.cpp/` for the logs.
- **Permission**: the Windows pipe's framing over a Unix socket. The manager judges `getpeereid`'s
  uid by group membership through `mbr_check_membership`: `control` for `admin` or `pai`,
  `configure` for `pai`, `As` only from `_paibff`.
- **Sign-in**: PAM through `libpam.2.dylib`.
- **Devices**: Metal rows (`MTL0`) through the existing probe parse; NodeInfo from `sw_vers` and
  `sysctl`.
- **Unverified until a macOS CI run**: every launchctl flag, PAM and Metal on the runner. A real Mac
  is needed for a model on Metal.

## Isolated data-root tests (TS2, decided 2026-11-28, test-only): built 2026-11-28 (TS2a bac59421, TS2b 0d890104, TS2c 2c064a52)

**The problem.** The data root is the process-wide environment variable `PRIVATE_AI_DATA_ROOT`, set
by `paths::redirect_for_tests`, and every path function reads it on each call. So every phase that
redirected ran inside one `data_root_e2e` test per crate, in sequence, stopping at the first failure,
taking minutes.

**The options.**
- (a) Thread a `Paths` value through `Manager`, the D-Bus and pipe servers and the core paths API.
  Large production churn, and a missed call site silently reads the real tree. Rejected for now.
- (a') A thread-local root. The manager's work also runs on threads it does not own (zbus's executor,
  the `blocking` pool, spawned workers), where a thread-local is unset and the real root would be
  read. Rejected as unsafe.
- (b) cargo-nextest, one process per test. Not installed, and `cargo test --workspace` is the user's
  command. Rejected as a requirement; it still works, since (c) runs under it.
- **(c) Chosen: each phase is its own `#[test]` that re-runs itself in a child process.** The parent
  spawns `std::env::current_exe()` with `--exact <its test path> --nocapture` and a marker variable;
  the child, seeing the marker, sets the redirect and runs the body. libtest runs the parents in
  parallel, each child with its own global root, under plain `cargo test`. No production code changes.

**The helper** (`pai-core`'s `test-support` feature, `isolated(test_path, body)`): in the child, a
tempdir, `redirect_for_tests`, the body; in the parent, spawn the child, forward its output, and fail
unless it exited 0 **and** its output reports exactly one test passed (a mistyped path makes libtest
run 0 tests and exit 0, which must fail). The child runs under a 120 s bound, its whole process group
killed when it runs over. The manager's lib suite went from 7 min 39 s to 4.1 s.

A phase that fails intermittently alone is a timing defect of that phase, to be fixed in its own right.
Isolation removes only the interference between phases.

## The gateway (R11, `PLAN.md` step 10 item 14 "The router"): GW1 to GW5 and GW4m built (bf02f17b to f3f33e59, 2026-12-03 to 12), enabled and running on this node since 2026-12-10; GQ1 to GQ5 and GQ7 built; the routing synopsis GS111 built 2026-12-18; GW6 to GW10 designed, not built

One OpenAI-compatible endpoint: a client holds one address and one API key, names a model, and the gateway
sends the request to a backend that serves it. "Router" below means llama-server's own router mode, which every
instance runs. llama.cpp facts were read in the v1.1.0 clone (17152752), `tools/server/` unless another path is given.

**User, 2026-12-03:** the gateway is a separate service that balances several services on several servers (a
requirement change: the first design put it in the bff). The instances' own ports stay without a key, and the pages and guides say so;
a request may autoload a model, as today; plain HTTP on the LAN, as the admin UI. The same day, later: **it receives its
configuration from the manager or the director, whatever machine it is on**; it lists every model of the node's instances,
stopped ones included, and a request may make the manager switch engines ("Switching engines"); one name on two servers is balanced only when
both run the same model profile; local instances come from the manager. So the gateway is a data plane with no
declared backends: a foreign OpenAI-compatible server, upstream keys for it and its TLS are out until asked (they would
be rows of the source's answer, never a file of the gateway).

Built: GW1 (bf02f17b), GW2a to GW2c (b81805a1, 374a61c8, 9024c488, 5bf64a56), GW3a and GW3b (5f03e38f, df4c6071),
GW4a and GW4b (ddd664f5, 8301de8d), GW4m (0e1ddf16), GW5 to GW5h (95d5b4e1 to f3f33e59, the page in 286dd3c9).

### What exists

The facts of llama-server the design rests on:

- Each instance is a router over its rendered `models@<id>.ini`. No launch passes `--api-key` or
  `--cors-origins` (`pai_core::launch::server_args`), so CORS is `*` (`common/common.h` 678) and **an instance's
  port asks nobody who they are**.
- The router picks the model by the body's `model` (`proxy_post`, `server-models.cpp` 2165), an alias
  resolved first. An unknown one is 400 (`router_validate_model`, 2029). Unloaded, it is loaded and the request waits
  (`ensure_model_ready`, 1591), evicting idle models past `--models-max`, unless autoload is off at launch or by
  the query `?autoload=false` (`is_autoload`, 2048): then 400 `model is not loaded`.
- `GET /models` answers per model `id`, `aliases`, `source` (`preset`, `models_dir`, `cache`) and
  `status.value` (`unloaded`, `loading`, `loaded`, `sleeping`, ...: `server-models.h` 52-72), and also the child's
  argv and preset text, paths included (`get_router_models`, 2214-2260). With the models folder as
  `LLAMA_CACHE` it lists cached files no profile names. It starts nothing. A router answers `GET /v1/models` with
  the same handler (`server.cpp` 181, 550), so one path reads a router (rows with `status` and `source`) and any
  OpenAI-compatible server (rows without).
- A client that goes away stops the work: the handler's `should_stop` is the socket's `is_connection_closed`
  (`server-http.cpp` 808), read at each result (`server-context.cpp` 5508) and while waiting for a load
  (`server-models.cpp` 1674). **Except with the header `X-Conversation-Id`**: the request is then a resumable
  session which a dead socket does not cancel, replacing any session of that id (2176-2183, `server-stream.cpp`
  578-603), and that a later `/v1/stream` can read. The gateway must never forward it.
- Streams carry an SSE comment every 30 s (`common.h` 656, `server-context.cpp` 5511); llama-server's own read and write
  timeouts are 3600 s (`common.h` 654), its body cap 100 MiB (`vendor/cpp-httplib/httplib.h` 142).
- Tokens: a whole answer ends with `usage` and `timings`. A stream has `usage` only when the client asked
  `stream_options.include_usage`, but its last chunk carries `timings` either way (`server-task.cpp` 494-510,
  713): prompt tokens are `cache_n + prompt_n`, completion tokens `predicted_n` (`server-common.cpp` 149-156). So the
  log needs no change to the request.
- The model id clients send is the profile's display name; its charset is letters, digits, `.`, `-`, `_`, and it is
  unique in ONE node's pool, case ignored (`checks::model_profile_id`, `profile_ids::check_names_unique`): two
  instances of a node serving a name serve the same profile; two nodes may give one name to different models.
- The prompt cache is the instance's own: the slot whose prompt is most similar is chosen
  (`--slot-prompt-similarity`, `server-slot-sched.cpp` 371-420), idle slots kept in RAM (`--cache-ram`). A conversation moved to
  another backend is processed again from its first token.

### The service

| Option | For | Against |
| --- | --- | --- |
| **A. Its own binary `pai-gateway`, crate `crates/gateway`, over `pai-core` (chosen)** | The process that faces clients links only what it uses; installable alone | One more binary and package |
| B. A role of `pai-bff` | No new crate (axum is there) | Brings the web UI and the `As` client code; the package is tied to `-core` |
| C. A role of `pai-manager`, as the director | The precedent | Puts an HTTP client and later TLS in the binary that runs as root; needs `-core` on a pure balancer machine |

The director is a role because it shares the manager's protocol and checks; the gateway shares neither.

- **Package** `private-ai-framework-gateway`, at the framework's version, requiring no other package. It carries the binary
  (`/usr/libexec/private-ai/pai-gateway`: a service, not a command), `private-ai-gateway.service`, its sysusers entry and
  `gateway.ini`; its texts are in `crates/core/strings/cli.toml`, embedded by `pai-core`. So it installs on a machine with
  no manager, engine or bff; there it works only with the director (step 14). Until then it is useful only beside `-core`,
  which is not a package relation.
- **No D-Bus policy of its own**: the bus lets everyone call `org.privateai.Manager1` and the manager decides (`is_gateway`
  before any file is read). A policy for the account would be a second place for one rule, in a package that installs
  without the bus name.
- **Scriptlets**: nothing enables or starts it; an upgrade is `try-restart` (a stopped one stays stopped); a removal stops
  **and disables** it, so a package removed and installed again is off. Switched on and off through the manager (NS7:
  `pai gateway on|off`, Settings > Gateway).
- **Identity**: the system user `private-ai-gateway`, in no other group, the bff unit's hardening, no capability (so a port
  of 1024 or more). It writes no file and reads one. Shipped disabled.
- **Bootstrap** `/etc/private-ai/gateway.ini` (root, 0644, kept on upgrade), `[Gateway]`: `Bind` and `Port` (default
  `localhost`, 23600; an earlier `Listen` converted at the manager's start, "Bind addresses as a choice"), `Source`
  (`manager`, the default when absent; `director` is refused until step 14), the limits `InFlight`, `QueueLength`,
  `QueueWait`, `BodySize` ("Waiting for a place"), `AffinityTtl` (GW5c) and the four keepalive keys ("TCP keepalive on
  the gateway's sockets"). Any other key or value, a `[Backend x]` section included, stops the service with an error (a
  leftover must not look applied). Written only through the manager (`SetNodeSetting("gateway")`).
- Where the gateway's package is on a manager's machine, the manager's address check (`check_binding`, `proposed_port`)
  also judges `gateway.ini`'s address beside the web service's: a create, `SetInstanceAddress` and the save of a server
  file meet it, refused as `AddressInUse` naming `private-ai-gateway`. No file (the package not installed) holds nothing;
  a file with no address holds 23600; one that cannot be read or parsed holds nothing, as `bff_cfg::listen_at`. The unit
  enabled or not is not asked.
- **The unit**: `Restart=on-failure`, `RestartSec=5`, `StartLimitIntervalSec=120`, `StartLimitBurst=12`, `Wants=` and
  `After=network-online.target`, `LimitNOFILE=8192` (GQ2). Exit 1 is retried for about a minute, which a LAN address or
  a port that frees late needs, then the unit is `failed` with one `config` line a try. After a fix:
  `systemctl reset-failed private-ai-gateway`, then start (systemd.unit(5), systemd.service(5)).
- A `gateway.ini` it refuses or cannot read, and an address it cannot bind, are exit code 1 and one line
  `{"event":"config","error"}`, its text from `cli.toml`, naming the section or key (or the address that did not bind),
  never another value of the file. No file is the defaults.
- At a stop it stops accepting, gives open requests 5 s and drops them: "The listener". The service is restarted by its
  own package's upgrade only, so a deploy of the other packages cuts no generation.
- **Step 14**: the gateway is the data path, the director the control path: "Where its configuration comes from".

### Where its configuration comes from

One answer, the same from both sources: `{revision, keys: [{id, sha256}], keyless, options, backends: [{name, address, state, group, startable, models: [{name, profile}]}]}`.
`profile` is an **opaque token the gateway compares for equality only**: that is what keeps the cross-node question out of it.

**One node: the manager.** The read `GatewayConfig()`, pulled each 5 s (a D-Bus call, a pipe call on Windows).
- **Identity**: `Authority::is_gateway`, as `is_bff`: the caller's uid is `private-ai-gateway`'s (an unknown uid is
  nobody), on Windows the token's SID equal to the constant of `NT SERVICE\private-ai-gateway`:
  `S-1-5-80-2204959170-1039471563-1536988270-1261409399-75162194` (SHA-1 of the upper-case name in UTF-16, the rule that
  gives `BFF_SID`; check with `sc showsid private-ai-gateway`). The pipe's SDDL gains it in GW8. Anyone else is
  `NotAuthorized`, the bff included; the gateway's account may call only this and `EngineSync` (GW6). `is_gateway` is
  `NotAuthorized` first thing in `authorize` and `authorize_quietly`, before polkit or the token is asked, so adding the
  account to `pai` by mistake opens nothing; a call naming a principal is refused already (`is_bff`). Reads with no gate
  (`ListInstances`, `Status`, `Version`, the open files) stay open to it as to any local account. A compromised gateway
  therefore reads hashes, addresses and names, asks for marked instances under the manager's own rules, and names no user.
- **Content**, built by the manager per call: the key hashes, `keyless` ("No key, no header"); each instance, running or
  not, with its `state` (`running`, `starting`, `stopping`, `stopped`, `failed`), group and startable mark, its address
  (first `Hostname` entry or the `Bind` choice's first address, wildcard or blank the loopback of its family; `Port`;
  the launched address while pending restart: "The address of an instance pending restart") with the model names and
  profile ids of its render, from `models@<id>.ini` against the pool's names. `profile` is the model profile's generated
  id: two instances of a node serving one profile balance, whatever their entries (placement) are. A name the render
  holds and the pool no longer does has no row.
- **What cannot be read**: a key record that does not parse, 65 keys included, is an answer with `keys: []`,
  `keyless: false` and one log line when it begins: the manager writes it atomically, so it is no transient state, and
  the gateway's last good answer must not keep a key someone removed by hand. An **I/O error** on it, or on
  `instances.ini`, `models.ini` or `instance-profiles.ini`, fails the call, and the last good answer stays. One instance
  never fails the call: no render or an unreadable one is a row with no models; an address that does not resolve, or a
  state the service manager cannot give, is no row. Names resolve with no lock held.
- **At most 512 KiB** of JSON: half the pipe's frame (`MAX_FRAME`, 1 MiB). Rows in id order; the first that does not fit
  and those after it are left out, with a log line when it begins. Keys are never left out (64 at most), so revoking
  always works.
- **A row is named `llama.cpp-<id>` and carries no label**: the id is in the name and never changes, while a label does
  and would start a new metrics series and break a log search. Whoever shows it joins the label by id.
- `options` is empty so far; GW9's trusted proxies are its first key, in the manager's record beside the keys.

**The pull**: on a blocking thread, so a slow manager delays no request and no probe. **At most one in flight**: a tick
while one runs starts none, so answers are applied in order. Past **5 s** it is noted `no reply` and goes on; its **late
answer is applied** (nothing newer exists, and the next tick replaces it). The connection is made at the first pull, not
at the start (a manager that is down does not stop the gateway), and **dropped after any failed call**, so the next pull
connects anew. An applied answer's new or reset rows are probed at once.

**Pull, not push**: the gateway holds no listener but the client one, a source that restarts needs no list of gateways,
and 5 s is enough for a revoked key.

**The last good answer** is kept in memory while the source does not answer, with no limit, and the failure is one log
line. Probes still drop dead backends; a key cannot be deleted while the manager is down, because the manager deletes it.
No answer since the start: 503 for everyone (fails closed). Not written to disk: the manager is on the same machine. An
answer that does not parse, or holds an unparsable hash or address, is no answer: the last good one stays.

**Several nodes: the director (step 14, not designed further here).**
- The gateway is an enrolled client of a third kind: it joins with a one-time code like a node, gets a P-256 leaf of the director's CA under a name of its own (`<name>.gateway.pai.invalid`),
  and pulls the same answer over TLS 1.3 mutual from the director's store and renewal listener (23602). Its certificate opens that read alone, is accepted by no node,
  and is revoked as a node's is. The private key is the gateway account's, so this adds a state directory.
- There the last good answer goes to disk (0600, hashes only) so a restart survives a director that is down; a network split can delay a key's revocation, so the cache has a limit, proposed 24 h.
- **One source at a time**: with `Source = director` the local manager's keys and instances are not asked for; its instances come as that node's rows.
- **The same profile on two nodes**: ids are unique per node only ("Instance profiles across nodes"), so equal ids on two nodes mean nothing. The director answers one token for
  two nodes only where it pushed the profile to both and each node reports a section equal to the pushed one, name key aside and the file compared by the store's sha256, not by path. A node's own profile, or one edited on a
  node after the push, gets a token of its own (`node/id`): not balanced, until a push converges it. Entries (placement) may differ.
- **The same name, different tokens**: an unqualified name is 400 `model_ambiguous` and lists as `<name>@<node>` each, which is also how it is asked for. Cannot happen on one node.
  Step 14 takes this, how the gateway's data path to a node's instance is protected (TLS or an instance key: an instance's port is open and clear today), and the fleet's keys.

**Who writes what.** Keys belong to the source. Manager: `gateway-keys.ini` in the framework's config folder, root only
(0600; SYSTEM and Administrators), atomic, under `writing`; verbs `CreateApiKey(name)` (the key once), `ListApiKeys()`
(no hash), `DeleteApiKey(id)`, guarded by `configure`, so members of `pai`, each with its `As` form (the keys card of
Settings > Gateway); `pai key create <name> | list | delete <id>`. The manager draws the key; records and logs name the id
alone. `CreatedBy` is the caller's account name, or the principal of an `As` call. With the director, its own record and
the same command on its machine.

**The table and health.** Each backend's `GET /v1/models` every 10 s, 2 s bound, 1 MiB, for liveness and the load state: a row counts when the source's answer names it for that backend **and** the
backend lists it with `source` `preset`, or with no `source` key when the backend is a Strata instance (its `/v1/models` has none and serves one model; the flag is the manager-made row name prefix `strata-`, `STRATA_ROW_PREFIX`); any other or null `source` is dropped, so a renamed or not yet reloaded model is not routed to. Up at the first answer, down at 2 failed probes or at once on a refused connection; one log line per change.
- Only the state `running` is probed and routed to (`starting`, `stopping`, `stopped` and `failed` are not): a row that leaves it loses its health at once. A stopped one's names come from its render alone.
- Health is keyed by the backend's name and holds the address it was measured at: an answer with another address, or a row gone or no longer `running`, resets it to unknown (not routed to), and a probe in flight for
  the old address is discarded. A row new or reset is probed at once, not at the next 10 s.
- Match: `model` exactly a listed name (no aliases: the source names one). None: 404 `model_not_found`; listed and every backend down and none startable: 503.
- Listed: the names of running instances and of stopped **startable** ones.
- A running Strata backend whose `/v1/models` is empty has lost its engine process: its server answers `/health` 200 and restarts the
  engine at the next chat request (read in its `terminal/serve/server.py`, seen 2026-12-20). It is down (one log line, not listed), and a
  request for the exact name its configuration serves still goes to it when no routable backend serves that name, never twice for one
  request; the wait is the ordinary first-byte limit. An empty list from llama.cpp changes nothing.
- `GET /v1/models`: each listed name once, sorted, `{id, object: "model", created: 0, owned_by: "private-ai"}`. Built, never relayed: argv and paths stay inside.
- Loading a model in a running instance stays the instance's (autoload). Starting a stopped one: "Switching engines". Later engines: the backend's row gains what its probe needs.
- Nothing a client sends selects a host, and no redirect is followed: no SSRF. **Loop guard**: it sends `X-Private-AI-Gateway: 1` and answers 508 to a request that carries it.
- Port squatting: after a stop a local process may take the port and read a prompt, up to 5 s with the source up; accepted, the port being open to local users anyway.

### The address of an instance pending restart (the gateway bug of 2026-12-10, `PLAN.md` 13f): built 2026-12-13 (cdacb100)

**The bug.** `GatewayConfig` answered each instance's address from the saved record (`gateway_backends` over
`instances.ini`). An address or port save moves the record and re-renders `launch@<id>.ini` at once (the rewrite
that moves the pair digest and makes the instance pending restart), so the address the running llama-server listens on
was on no file: the gateway routed to the new address, the probe marked the row down, and requests got 503
`model_unavailable` until the restart. The render cannot be the source: a save rewrites it.

**The decision: the `applied` file carries the launched address.** The one moment the launched address is known is the
launch, and the one file written then is `applied` (the pair digest, IP3c, "Convergence"):

- Line 1 stays the pair digest, lowercase hex. `applied_digest` reads the first line only, so `pending_restart` and
  `pair_moved` compare as before and a one-line file of an earlier install still reads.
- Line 2 is the launched host: the first `--host` value the launch passes. A `Bind` choice, the first address it
  resolves to over the machine's interfaces (`bind::resolve`, the first of `bind::llama_host`); otherwise the section's
  first `Hostname` entry as written, a literal or a name.
- Line 3 is the launched port, the render's `Port` (the drawn one for a Dynamic port).

`write_applied` derives the address from the launch render it already reads for the digest, in `run-instance` before the
exec and in the Windows launcher before the spawn, both only once the launch resolved. A failure to read the render or
resolve writes the digest alone (fail-soft, one log line), and the gateway falls back to the record.

The gateway's read: for a row pending restart and `running`, the address is the launched one when `applied` holds a
readable pair of lines: an IP literal as it is, an unspecified one the loopback of its family, a name through the
resolver, on the recorded port. Any miss answers the record's address. A row not pending restart, and a stopped one,
keeps the record's address. The reads are per instance and fail soft to that row's record address, never failing the
call.

**Why the `applied` file, and not the alternatives.**
- (a) the `applied` file carries more than the digest (chosen): the one file already written at the one
  moment the address is known, on both OSes, by the instance's account, fail-soft; the digest keeps its
  shape; the drift compare is untouched.
- (b) a separate file in the instance's state dir: a second file to write, read and keep in step with
  `applied`, a second failure mode, for no gain; the pair could disagree.
- (c) the row carries a pending-restart flag and the gateway keeps the last address it saw: the gateway's
  memory does not survive a gateway restart, so the fix lapses exactly when a pull has not run yet; it
  moves the decision into the gateway, against "the fix is the manager's"; and the manager already answers
  the drift, so the flag would be a second truth.
- (d) ask the engine or the OS for the bound address: a new probe on the data path, a new failure mode,
  and the manager's drift read deliberately asks nothing of the service manager; the engine has no
  bound-address endpoint this framework owns.

The stored form is the launch's own `--host` value: a `Bind` resolved at launch stays the address the engine bound even
if an interface moves since, and a `Hostname` name is resolved at pull time as the record path resolves it, so DNS keeps
following for names.

**The gate.** `pending_restart` (true also with no `applied` file) rather than `pair_moved` (a record required): with the
fallback to the record both give the same address, and `pending_restart` is the word the instance rows and the page show
as "Pending restart". The `running` gate keeps a stopped row on the record's address (it listens nowhere).

**Trust and failure.** No boundary moves: the gateway's account is still the only caller answered, and it already reads
addresses. The `applied` file is written by the instance's account, as its digest already is, so a bogus address can
misroute only that instance's own row, to an address its own account could already serve. Every miss fails soft to the
record's address. Edges: a Dynamic port reads as pending like any port move; an instance launched before the change has
a one-line `applied` and answers the record's address until its next start (no migration); on Windows the launcher
writes `applied` in the engine's state dir the same way. A Strata instance gets the same record and rule from its own
launch: "Strata as the second engine" section (10).

### Balancing

The workload is conversations whose context grows slowly: the prompt cache is worth more than an even load, since moving a long
conversation costs a whole prefill. So **sticky by conversation, least in flight for a new one**.

| Policy | Verdict |
| --- | --- |
| Round robin, or least in flight for each request | Loses the prompt cache at each turn: rejected for chat, right for embeddings and rerank |
| Fixed order (loaded, then lowest name) | Keeps the cache, never uses the second server |
| **Conversation affinity, then least in flight (chosen)** | Keeps the cache; a long conversation can queue behind another on its backend while one is idle, accepted: a wait is usually shorter than the prefill, and nothing measured says otherwise yet |

- **Candidates** are the healthy backends whose token for the name is one and the same.
- **Choice** for a new conversation: the model `loaded` or `sleeping` first, then `loading`, then the rest; within these the fewest requests
  this gateway has in flight there; then the backend that served longest ago (so even idle servers share), then the name.
- **The conversation's key** (GW5): a SipHash of the API key's id, the model, and the raw bytes of `messages` up to and including the first
  `user` one (`prompt`'s first 1 KiB on `/v1/completions`; `input` likewise, a list's first element, on `/v1/responses`), with a random
  per-process key. The history only grows, so each turn gives the same value; a client that compacts its history starts a new one, whose cache is
  lost anyway. Held in memory only: 4096 entries, the oldest dropped, idle past `AffinityTtl` (`gateway.ini`, 60 to
  86400 s, 3600 by default, GW5c), the clock restarting when a response ends (GW5e). Never logged.
- A sticky backend that is down or no longer lists the model: a new choice, which sticks; a failover moves the
  conversation to the backend that answered (GW5h).
- **Failover, once, and only before any byte reached the client**: on a failed connect, a connection lost before the response
  headers, or a 502 or 503 answer. Not on a timeout, 429, another status or anything after the first byte. A lost
  connection may have computed for nothing; a completion has no other effect. The retry goes to a backend not tried yet, **of the profile the first choice had**, even if the answer changed meanwhile. A 502 or 503 is not a health signal.
  **With no other backend to try** (the usual node has one), or at the second try, a 502 or 503 the backend answered is **relayed as it is**, `Retry-After` included: it says why ("Loading model"), and ours would hide it. Our 502 is for a connection that failed or was lost, or a head that is no final answer (a 1xx, `101` included: `upstream_failed`). Nothing left after a
  first try is never 404 or `model_unavailable`, even if the row went meanwhile. A **refused connect takes the backend down at once**, as a refused probe does (same address and generation), so the next request does not meet it.

### Switching engines (user, 2026-12-03): the manager decides; designed, not built (GW6, GW7)

A request for a model no running instance serves, on a stopped startable instance, makes the manager start it, after stopping the running
instances of its exclusive group. One engine per instance, profiles unchanged; an instance outside any group is never stopped by this.
**The manager alone decides, and restarts the engine or blocks the request** (user): the gateway says what is asked and what it has in flight, and obeys. It applies no mark, group, stay or limit.

**Declared** in `instances.ini`, per instance, written by the manager alone (`configure`, so `pai` members; each verb with its `As`):
- `ExclusiveGroup = <word>` (the tag word rule), at most one an instance: `SetInstanceGroup(id, group)`, blank removes; `pai instance group <id> [<word>]`. While one member runs, it may be stopped to start another.
- `GatewayStart = true`, absent is off (user): `SetInstanceGatewayStart(id, on)`; `pai instance gateway-start <id> on|off`. Off: no request ever starts it, whatever stopped it. The mark is the hold, a hand stop is not.
- **Boot**: a switch never writes the boot flag; `SetBootEnabled` and `SetInstanceGroup` refuse a second member enabled at boot (`exclusive-group-boot`).
- **By hand**: `Start` of a second member stays allowed; the next switch stops every other running member.

**The verb: `EngineSync(report) -> answer`**, JSON text of at most 64 KiB, answered to `is_gateway` alone, at once. It carries state, never a command, so a repeat is harmless.
- Report: `{session, epoch, wanted: [{profile, key_id}], in_flight: {<backend>: n}}`. `session` is drawn at the gateway's start; `wanted` is every profile token with a request waiting; `epoch` the last one answered to it.
- Answer: `{epoch, closed: [<backend>], verdicts: [{profile, verdict, key, retry_after}]}`. `verdict` is `ready` (a running, not closed instance serves it), `wait`, or `refused` with a key. `closed`: admit no new request there.
- Called with each `GatewayConfig` (5 s), at once when a new profile is wanted, and each second while something is wanted or closed.

| Shape | Verdict |
| --- | --- |
| A command (`ActivateInstance`), policy in the gateway | The first design: a compromised gateway skips the stay. Rejected |
| A long poll per waiting request | Holds a manager thread per client for minutes (the pipe is one request, one reply); a lost reply is ambiguous. Rejected |
| **Level-triggered sync, polled (chosen)** | At most 1 s later; no state to repair after a crash of either side |

**In the manager**: one `Switcher` per node with its own small mutex, read and written by the verb, and one thread that steps it each second. Neither holds `writing` while waiting; only the start and the re-key check take it, as `start` does. In memory only.

| State | Leaves when |
| --- | --- |
| Idle | A wanted profile has no running instance and an eligible stopped one: marked, with model profiles, not being re-keyed, not cooling, its group's active members up for the stay of **120 s** (from when the manager saw them active, or from its own start). Nothing to stop: to Starting; else Draining |
| Draining | The group's running members are `closed`, `epoch` raised. **Ends well** when every live session has reported the new epoch with none in flight there, and the engine's own `/slots` shows no `is_processing`: to Stopping. **No one wants the target any more**: reopened, Idle. **300 s**: reopened, Idle, its waiters `refused` `engine-busy`, no new drain of that group for 60 s |
| Stopping | Each is inactive (260 s; its stop saves the conversations): to Starting. Not: `refused` `engine-failed`, Idle |
| Starting | The target is active (670 s): Idle. Failed: it is stopped, the members this switch stopped are started once, the target cools 10 min (`refused` `engine-cooling`) |

- **Which target**: the profile wanted longest, by the manager's own clock from the first report of it (a report cannot claim an age); among its instances the one that stops fewest, then the lowest id. One switch at a time per node; other wanted profiles `wait`. All waiters of a profile share the one start.
- **No starvation, no thrash**: past the stay the drain begins whatever traffic the active member has; alternating clients cost one switch per stay.
- **Draining direct clients**: the manager asks the members' port `GET /v1/models`, then `GET /slots?model=<m>&autoload=false` of the loaded ones (`server-context.cpp` 834, on by default, `common/common.h` 710), 2 s, 1 MiB, only `is_processing` read; no usable answer counts as idle. So a gateway that lies about its
  in-flight cuts no running answer either. A direct request after the last look is cut: accepted. The cost: the manager, root today, reads an instance's HTTP answer (bounded, safe Rust; the unprivileged manager of step 14 takes the exposure away).
- **A gateway that crashes or hangs**: a session silent for 15 s is gone, its wants with it and its in-flight counted as none (its connections died; `/slots` still guards). Mid-drain with no one left wanting: reopened. After the stop was asked the switch completes.
- **A manager that restarts** mid-switch forgets it: the next sync asks again, and closed is open until it answers so. While it does not answer, the gateway holds its waiters and obeys the last `closed` for 15 s, then admits again: an unreachable manager cannot switch.
- **A person's `Stop` of the target wins**: Idle, nothing restarted. The log has `switch`, the target, the key ids that wanted it, what stopped, the outcome.

**In the gateway**: `ready` is relayed once the backend's probe is good (which is also the readiness on Windows, with no `wait-ready`); `wait` holds; `refused` is 503 with `Retry-After` (codes `engine_busy`, `engine_failed`, `engine_cooling`). What stays its own is about its connections only: 16 held requests
(429 beyond, so a switch never takes the embedding's places; with GQ1's queue a held request must give its place back while held, or it blocks the queue behind it: GW7 settles it), 15 min each (503), a client that leaves is no longer wanted.

**Keeping the client**: a streaming request held longer than 10 s gets 200, `text/event-stream` and an SSE comment each 15 s (llama-server's own ping is one); from there a failure is a `data:` error event and the end, and an upstream answer that is not a stream becomes that event. Comments are no first byte for the failover. A non-streaming
client gets nothing until its answer. Affinity entries of a stopped backend are dropped.

**Denial of service.** Any key, or a compromised gateway, can make the node switch between marked members once per 120 s plus the drain, costing the others their prompt caches (kept only where the instance saves its state). Neither can skip the stay, the marks, the groups, the drain or the cooling. The manager's log names the keys.

**The director (step 14)**: the same report and answer. Each node's manager stays the one that decides for its node; the director forwards a gateway's wants to the node it picks and adds each gateway as a session, so several gateways drain together. A running instance on any node is preferred to a switch.

### Authentication: API keys

- **Every request needs a key while the node has one, from the loopback too** (with none, no key is asked: "No key, no header" below), in `Authorization: Bearer` or `X-Api-Key` (as llama-server: `server-http.cpp` 358-368).
  The scheme `Bearer` is read in any letter case (RFC 9110 11.1), the key exactly. A non-empty `Authorization` decides alone, `X-Api-Key` is read only without it; a repeated header is 401.
  Only `GET /health` answers without; `GET /metrics` needs one too. Every key may use every model; no expiry in the first build.
- **Shape**: `pai_<id>_<secret>`, id 8 hex digits (`ids::generate_id`), secret 32 bytes of the OS source in hex.
- **Stored** by the source, above; the gateway holds hashes only. `[<id>]`: `Name`, `Sha256`, `Created`, `CreatedBy`; at most 64. Plain SHA-256: NIST SP 800-63B-4 asks for a password
  hashing scheme only for look-up secrets under 112 bits, and these have 256 (https://pages.nist.gov/800-63-4/sp800-63b.html, applied by analogy).
  Compared over all 32 bytes without an early exit. A record file that does not parse answers no keys and `keyless: false`, with a log line at the manager: nobody is authenticated (only a record absent or with no section opens, "No key, no header").
- A deleted key dies within 5 s of the source answering; admitted requests run on.
- **Record rules**: `Created` is unix seconds, a non-negative `i64`. `Name` and `CreatedBy` follow the text rule of the server profile names
  (`profile_ids::check_name`): trimmed, 1 to 64 characters, no control character, `;` or `#`; blank refused; names need not be unique.
- A wrong, missing or unknown key is one 401; no lockout against a 2^256 guess. No cookie, no CORS header, `OPTIONS` 405 (after the key); no `Host` guard, there being no ambient authority.

### No key, no header (user, 2026-12-11): built 2026-12-11 and 12 (NK1 6999c8c6 to NK6 2c7bac05)

**User, 2026-12-11:** "remove the mandatory header when no key is set". While the node has **no gateway key**, the routes that need a key answer without one;
once one key exists, every request needs a valid key, as above.

**Fail closed: the manager says "read, zero keys" in so many words.** `keys: []` alone means three things: no record, a
record with no section, and a record that does not parse. Only the first two may open. So:
- `GatewayConfig` carries a top-level **`keyless`** (bool), in the revision's hash and the 512 KiB bound like every
  field, `true` only when `read_records` gives `Ok` with no record (the file absent, or parsed with no section). A record
  that does not parse, is not UTF-8, or is over its size stays `keys: []` with `keyless: false`: closed, with its one log
  line. An I/O error still fails the call.
- `gateway_config_of` reads `keyless` as optional: **absent is `false`**, a value that is not a bool is no answer. An
  older manager therefore closes a new gateway, and a new manager's field is ignored by an older gateway. Both skews fail
  closed, so the gate needs no version handshake.
- The gateway's `Answer::from_config` refuses an answer with `keyless: true` and a key (no answer, the last good one
  stays): a contradiction is not read as either.
- **What stays as it was**: no answer since the start is 503 for every request, keyless or not; a failed pull keeps the
  last good answer, **its `keyless` included**. That opens nothing: the last good answer said "no key" from a record the
  manager read, and a key is created only by the manager. The one gap, a key written into the record by hand while the
  manager cannot read it, is the gap a deleted key already has. Dropping `keyless` on a failed pull was weighed and
  rejected: every manager restart would answer 401 to every keyless client for up to 5 s, for no key that exists.
- **The 5 s window**, both ways: after the first key is created the gateway answers without a key until its next pull;
  after the last key is deleted, requests without a key are 401 for as long.

**A request while the node has no key** is not authenticated at all: `Authorization` and `X-Api-Key` are **not read** (a key, a malformed one, a repeated header, all pass), and are still never sent upstream (the relay's header list).
A client configured with a key that was since deleted keeps working. While there are keys, nothing changes: no key, a malformed, wrong, deleted or repeated one is the one 401 with `WWW-Authenticate: Bearer`.
Keyless, an unknown route without a key is 404 and `OPTIONS` is 405: the routes are learned, as they are from any
llama-server. The same rule covers every route that needs a key, `GET /metrics` included.

**The `key` after the check** (`RequestLine.key`): `None` for a keyless request, so the log line has **no `key` field**.
No synthetic id (`anonymous`, `-`) is drawn: a later per-key feature treats `None` as one anonymous caller, and an absent
id cannot collide with a key's or be mistaken for one in a log search.

**Telling the user.** The state that needs telling is **open to the network**: the gateway enabled, the node with no key, and at least one address it listens on not a loopback one (`Bind = all`, an interface, a LAN address; `IpAddr::is_loopback` false, the wildcard included). Keyless on loopback only is not warned: any local user reaches the instances' own ports without a key anyway ("Trust boundaries").
- **One fact, computed by the manager**: `NodeSettings`' `gateway` object (`GatewayUnit`) carries **`open`**: `"no"` (a
  key exists, the record does not parse, or the gateway is not installed), `"loopback"` (no key, every effective address
  loopback) or `"network"` (no key, any other address, **or an address the manager cannot resolve**, **or a key record
  it cannot read at all**: unknown errs toward the warning; `service.rs` `node_settings`, `gateway_open`). It uses the
  same keyless rule as `GatewayConfig` (one function), so the page and the command never disagree with what the gateway
  enforces. `NodeSettings` asks no right; "this node has no key" is nothing a local user cannot learn by sending a
  request to the port.
- **Settings > Gateway** shows, while `open` is `"network"` and the unit is enabled, a persistent warning beside the
  switch and the address: anyone who reaches the address uses every model with no key; the ways out are a key or
  loopback. While `"loopback"`, the page says requests need no key, without alarm. The delete of the **last** key says,
  in its confirmation, that the gateway will then answer without a key.
- **`pai`**: `pai gateway on`, `pai key delete <id>`, `pai node set gateway-listen` and `pai node set gateway` print the
  same warning, once, when the state they leave is `"network"` with the unit enabled; `pai node show` prints `open`.
- **Logging**: the **gateway** logs one line when the mode of the installed answer changes, the first answer included,
  `{"event":"auth","mode":"keys"|"open"}`. The **manager** adds no line: the act that opens it (the delete of the last
  key) is already in its action record.

**What an attacker on each side can do.** On the network, while the node has no key and the gateway is not on loopback: everything a key holder can (every model, autoload evictions, switching marked instances, 32 places), with no record of who; that is the user's choice and the reason for the warning. With keys: as before. A local user who could write the record could open the gateway by emptying it, but the record is root only (0600; SYSTEM and Administrators), so that user is already root. A compromised manager could answer `keyless`; it can already answer any hash. Nothing a client sends can make an answer keyless.

**Decided by the user (2026-12-11):** keyless on a non-loopback address is allowed, with the warning; deleting the last key is allowed, its confirmation saying the gateway will then answer without a key; a key sent while the node has none is ignored, the request served.

Waiting until asked: a switch to require keys with none (the gateway off is that switch), a per-address allow list, keyless only for some models.

### The relay

- **Routes** (`POST`, JSON): `/v1/chat/completions`, `/v1/completions`, `/v1/responses`, `/v1/embeddings`, `/v1/rerank`. An allow list: `/slots`, `/props`, `/tools`,
  `/cors-proxy`, `/models/load`, `/lora-adapters`, `/v1/stream`, `/v1/chat/completions/control` and the rest are 404. Later: `/v1/messages`, audio, `/v1/realtime`.
- **Body**: read whole, up to `BodySize` (32 MiB by default; 413), 60 s (408), forwarded **byte for byte**, kept for the one failover. Only spans are read (`serde_json` `raw_value`), never parsed and
  written back: `serde_json` sorts keys, and the order of a tool schema's keys reaches the prompt.
- **Headers** up: `Content-Type`, `Accept`, `Host`, `Content-Length`, the loop guard. Nothing of the client's: no key,
  cookie, `X-Conversation-Id`, `Origin`, query string. Down: status, `Content-Type`, `Retry-After`, `Cache-Control: no-store`, the body as it arrives.
- **Client**, one module for the probes and the relay: `hyper` 1 (`client`, `http1`), `hyper-util` (`tokio`: `rt::TokioIo`) and `http-body-util`, over a `tokio` `TcpStream`: `client::conn::http1`, one connection a request, the address from the
  source, `Host` that address. No pool, redirect, proxy variable, resolver or TLS, which `reqwest` and hyper-util's `client-legacy` would bring. axum serves, as in the bff.
- **Cancel**: the upstream connection belongs to the answer's body. hyper drops the handler or the body when the client's socket ends (`half_close` false by
  default, `hyper` 1.12.0 `server/conn/http1.rs` 260-268, `proto/h1/conn.rs` 493), which closes the upstream socket and stops the slot. A load already started goes on.
- **Limits** (choices, not measured): `InFlight` places (32 by default), taken after the key check and before the body; past them a request waits in the queue ("Waiting for a place"); connect 2 s; 3600 s with no byte
  from upstream (llama-server's own figure; a load and a non-streamed generation send nothing). Worst case `InFlight` bodies of `BodySize`, which holds only because a body is read into **one growing buffer** (never grown past
  the limit, sized from `Content-Length` only as far as the limit and as bytes arrive): collected frames keep their own buffers and cost more.
- **The listener** (choices, not measured): the address may be on the LAN, so what a host with **no key** can hold is bounded. `axum::serve` gives none of it: it sets no timer, so hyper's 30 s header timeout does not run, it
  has no cap, and its connections are tasks of their own that nothing can end. So **a serve loop of our own** (`listener.rs`), the router unchanged:
  - `axum::serve::Listener::accept` (it retries accept errors), then per connection `hyper::server::conn::http1` (HTTP/1 only, no upgrade) over `TokioIo`, `TokioTimer`, with the router in `TowerToHyperService` behind an `Extension(ConnectInfo(peer))` layer, in a `JoinSet`.
  - **Headers and idle: 30 s, one figure.** `header_read_timeout` runs while the connection reads for a request head and has nothing left to write, the keep-alive wait included (`hyper` 1.12.0 `proto/h1/conn.rs` 224-272): a client that sends nothing, half a head, or no next request is closed. It does not run while a request is served,
    so a long generation is never cut by it. **The head is at most 64 KiB, checked in the handler**, first of all the checks: method, target and each header's name, value and 4 bytes; past it 431 in the error shape, with a log line.
    hyper's `max_buf_size` (64 KiB too) bounds the memory only and is not exact, since it counts what a read brought: past it hyper answers a bare 431 and closes, with no line. The body's 60 s is above.
  - **The connection cap**, derived: `InFlight + QueueLength + 32` (320 by default: "The connections cap follows"), a semaphore permit taken **before** the accept: past it new ones wait in the kernel's backlog, one log line `{"event":"connections","state":"full"}` when it begins. No cap per address: one
    host can fill it, in turns of 30 s; accepted, it blocks no answer in progress, and it goes to a later slice if a LAN needs it.
  - **The stop**: the listener is dropped, each connection gets `graceful_shutdown` (an idle one ends at once), 5 s for the `JoinSet`; then a flag is set and the set is aborted **and awaited**, so every request's guard drops while the flag is up and logs `shutdown` (`client-closed`
    otherwise), and its upstream connection closes with it. Last, the runtime's `shutdown_background`: a pull that hangs does not add to the 5 s.
  - **Write stall: 30 s, the same figure**, in an IO wrapper under `TokioIo`: a `poll_write`, `poll_write_vectored`, `poll_flush` or `poll_shutdown` that is `Pending` starts a timer, any progress clears it, its end is a `TimedOut` error that ends the connection (and with it the request, its line `client-closed`, and its upstream).
    The header timer does not cover this: a client with **no key** that pipelines requests and reads nothing stops hyper at the write, before it reads the next head, so enough such sockets would close the gateway (`hyper` 1.12.0 `proto/h1/conn.rs` 180-190, 224-283, `dispatch.rs` 168-181, 356-388). It also bounds a relay to a client that stops reading.
  - `TCP_NODELAY` on both sides, the accepted socket and the one to the backend: a token's chunk is not held back. TCP keepalive on both too ("TCP keepalive on the gateway's sockets").
  - Not covered: a client that reads a little every 30 s (no key needed; the cap is what bounds it, as for one that opens connections in turns). One that vanishes without a FIN during a silent wait is dropped by keepalive about 60 s after its last byte by default.
- **Errors**: `{"error": {"message", "type", "param": null, "code"}}`, messages in `cli.toml`, never an address, a path or a body. `code` is a string, `type` is llama-server's word where it
  has one (`tools/server/server-common.cpp` 104-133, v1.1.0); the rest are ours. A backend's own error is relayed as it is.

| Status | `type` | `code` | When |
|---|---|---|---|
| 400 | `invalid_request_error` | `invalid_body`; `model_ambiguous` (step 14) | Not a JSON object, no one string `model` |
| 401 | `authentication_error` | `invalid_api_key` | No key, a malformed, wrong or deleted one: one body, with `WWW-Authenticate: Bearer` (a MUST: RFC 9110 15.5.2) |
| 404 | `not_found_error` | `model_not_found`, `route_not_found` | |
| 405 | `invalid_request_error` | `method_not_allowed` | With `Allow` |
| 408 | `invalid_request_error` | `request_timeout` | The body took over 60 s |
| 413 | `invalid_request_error` | `request_too_large` | |
| 431 | `invalid_request_error` | `header_too_large` | The head over 64 KiB |
| 429 | `rate_limit_error` | `too_many_requests` (no place and the queue full), `queue_timeout` (the wait for a place ended), `too_many_waiting` (GW7) | With `Retry-After` (`1` for the first two) |
| 502 | `server_error` | `upstream_failed` | The connection failed or was lost, no backend left to try, nothing sent yet |
| 503 | `unavailable_error` | `not_ready` (no answer from the source yet), `model_unavailable` (listed, no backend up); GW7: `engine_busy`, `engine_failed`, `engine_cooling`, `switch_timeout` | |
| 504 | `server_error` | `upstream_timeout` | 3600 s with no byte, nothing sent yet |
| 508 | `server_error` | `gateway_loop` | |

- **Order of the checks**: the head's size 431; `GET /health`; no answer from the source yet 503 for every other request; key 401 (skipped while the answer is keyless); loop guard 508; route 404, method 405; a place, else the queue, 429 `too_many_requests` when it is full, 429 `queue_timeout` when the wait ends; body 408, 413, 400; model 404, 503.
  So, while the node has keys, an unknown route without a key is 401, and nothing about the routes is learned without one; `OPTIONS` without a key is 401 too.

### Waiting for a place (GQ1, user 2026-12-11): built 2026-12-11 and 12 (GQ1a 673c8c88 to GQ5c 7aed6b63); GQ6 (docs) open for `fe/briefs/api-contract.md`

**User, 2026-12-11:** Open WebUI's ingestion sent more than 50 embeddings at once and got 19 429s in 25 ms. Over the cap a request **waits in a FIFO queue, at most 256, up to 30 s each, and goes on when a place frees**; 429 only when the queue is full or the wait ends.
The same day, later: **the cap (32), the queue length (256), the wait (30 s) and the body size (32 MiB) are settings**, written only through the manager like `Bind` and `Port`; the gateway's address moves to Settings > Gateway, whose one Save writes the address and the four figures as one atomic write; a save restarts a running gateway at once; the end of the wait is its own 429 code.

**The queue: where it sits.** In the router, after the head's size, `/health`, the answer, the key, the loop guard, the
route and the method; before the body. `Shared.places` is a `tokio::sync::Semaphore` of `InFlight` permits, held across
the body read, the choice, the one retry and the answer, dropped with the answer's body.
1. A free place: taken, the request goes on (no `queued_ms`).
2. None: a **ticket** from a second semaphore of `QueueLength` permits, by `try_acquire_owned`. None left: 429 `too_many_requests`, `Retry-After: 1`, outcome `refused`. `QueueLength = 0` therefore is no queue.
3. With a ticket: `tokio::time::timeout(QueueWait, places.acquire_owned())`. The place comes: the ticket is dropped, `queued_ms` recorded, the request goes on. The wait ends: the ticket is dropped, 429 `queue_timeout`, `Retry-After: 1`, outcome `wait-timeout`, text `gateway-queue-timeout` in `cli.toml`.
- **FIFO** is tokio's: the semaphore queues waiters at the back and serves the front; a released permit goes to the front waiter, not to `try_acquire` (https://docs.rs/tokio/latest/tokio/sync/struct.Semaphore.html, "fair"; `batch_semaphore.rs` module docs), so a newcomer never passes a waiter at step 1.
- **Before the body, not after.** A waiting request holds its connection, its parsed head (64 KiB at most) and what hyper has buffered (its `max_buf_size`, 64 KiB), never its body: the worst case stays `InFlight` bodies of `BodySize`, whatever the queue length. The body's 60 s starts with the place. Reading the body first would let a per-model queue route by `model`, at the cost of up to `QueueLength` x `BodySize` held: rejected; one queue for all models is enough until a requirement says otherwise.
- **Routing and the retry** come after the place: a request in the queue has no model and no backend yet. The one retry runs under the place it already holds and never queues again. A request for an unknown model waits its turn and then gets its 404: accepted (the model is in the body).
- **`GET /v1/models`** takes no place and never queues.

**A client that leaves while waiting.** hyper drops the handler when it sees the client's socket end ("The relay", Cancel); dropping the `acquire_owned` future removes the waiter from the queue (tokio: "Cancelling a call to `acquire_owned` makes you lose your place in the queue", the same page), and dropping the ticket frees its queue place. Its line is `client-closed`, 499. A waiter that hyper did not see leave holds its queue place until its turn or its wait ends, and at its turn its body read fails at once, so the next waiter goes on. The cost is a dead waiter's ticket for at most `QueueWait`.

**The wait and the 3600 s.** The wait does **not** count toward the first-byte limit: that timer runs per try around `client::open`, after the place. A client's worst case is `QueueWait` + 60 s of body + 3600 s to the first byte. `ms` and `first_byte_ms` count from the request's start (what the client saw), `queued_ms` beside them, so the backend's own time to the first byte is `first_byte_ms - queued_ms`.

**What the in-flight counts and the manager see.** A waiter is at no backend: it has no `Slot`, so `Load.in_flight`, balancing, the metrics' `in_flight` gauge and the `in_flight` of a future `EngineSync` report count only requests that hold a place and chose a backend. A waiter is not in `wanted` either: its profile is unknown until its body is read. So the Switcher's drain is never held by the queue. The `queued` gauge has no label: a waiter's model is unknown, so a count per model cannot exist. GW7's held requests and the queue meet in one rule left to GW7.

**The stop.** A waiter is a request in progress: the 5 s grace, then cut with a `shutdown` line. No 503 to the waiters at the stop: the grace is shorter than any wait.

**The connections cap follows.** With a fixed cap a queue plus the places could not fill (each waiter and each place is one connection, HTTP/1 serving one request at a time). So `Limits.connections` is derived: `InFlight + QueueLength + 32` (the 32 for `/health`, `/v1/models` and the refusals), **320 by default, 5152 at the bounds** (1024 + 4096 + 32). File descriptors are then at most connections + `InFlight` upstream sockets + one probe per backend + the listeners: about 400 by default, about **6250** at the bounds. systemd's default soft limit is 1024 (`DefaultLimitNOFILE=` "defaults to 1024:524288", https://www.freedesktop.org/software/systemd/man/latest/systemd-system.conf.html), so the unit carries **`LimitNOFILE=8192`** (systemd.exec(5)). Past it an accept fails with `EMFILE`, which `axum::serve::Listener::accept` retries: the cap before the accept keeps the gateway under it. The unit is the `-gateway` package's, so it deploys with the framework, not the engine.

**The gateway's settings, one write (GQ2; user, 2026-12-11).** The figures are keys of `gateway.ini` `[Gateway]`, and the
address and the figures are one node setting, **`gateway`**, saved by one Save on Settings > Gateway.

| Field | Key | Default | Bounds | Refusal key |
| --- | --- | --- | --- | --- |
| `bind`, `port` | `Bind`, `Port` | `localhost`, 23600 | BL2's rules (`judge_listen_choice`) | BL2's (`bind-*`, `node-listen-*`, `AddressInUse`) |
| `inFlight` | `InFlight` | 32 | 1 to 1024 | `gateway-in-flight-invalid` |
| `queueLength` | `QueueLength` | 256 | 0 to 4096 (0: no queue, a 429 at once) | `gateway-queue-length-invalid` |
| `queueWait` | `QueueWait` (whole seconds) | 30 | 1 to 3600 | `gateway-queue-wait-invalid` |
| `bodySize` | `BodySize` (whole MiB) | 32 | 1 to 1024 | `gateway-body-size-invalid` |
| `affinityTtl` | `AffinityTtl` (whole seconds, GW5c) | 3600 | 60 to 86400 | `gateway-affinity-ttl-invalid` |

The four keepalive members follow ("TCP keepalive on the gateway's sockets").

- **Decided (user, 2026-12-11)**: the figures are settings; **one Save on Settings > Gateway for all the gateway's settings**, the address included, which left Settings > Network (that page keeps the Web UI and the instances' ports); that Save is **one atomic write** of the changed keys (one manager write under the `writing` lock, one revision over the section, all or nothing on a refusal, each refusal naming its field, one restart); a save **restarts a running gateway at once**; the end of the wait is its own 429 code, `queue_timeout`; **the bounds of the table** (wider than the architect's proposal of 1 to 256, 0 to 1024, 1 to 600 s, 1 to 100 MiB); the body size keeps 1 to 1024 MiB and the page's hint says llama-server refuses a body over 100 MiB.
- **What the bounds allow, plainly.** The gateway's body memory is at most `InFlight` x `BodySize`: 32 x 32 MiB = **1 GiB** by default; at the largest figures **1024 x 1024 MiB = 1 TiB**, which no node here holds: a gateway set near the maxima and then fully loaded is killed by the kernel's out-of-memory killer (and restarted by its unit) long before that. Waiting connections add about 128 KiB each (the head and hyper's buffer): 32 MiB by default, **512 MiB** at a queue of 4096. So the figures are the administrator's responsibility; the page and the docs say what a figure costs (`InFlight` x `BodySize`), and nothing refuses a combination. Two limits beside the gateway's: llama-server refuses a body over 100 MiB itself (`vendor/cpp-httplib/httplib.h` 142), so a `BodySize` over 100 only lets the gateway read the body before the backend answers 413; and the body must arrive within the fixed 60 s, so 1024 MiB needs about 17 MiB/s from the client. 0 is refused for all but the queue length.
- **The write shape**, weighed:

| Option | For | Against |
| --- | --- | --- |
| **A. A new setting `gateway`, value `{bind, port, inFlight, queueLength, queueWait, bodySize, ...}` (chosen)** | One name for one Save; the address code (`judge_listen_choice`, `probe_bind_choice`, `bind_form`) is called, not copied; `gateway.listen` keeps its meaning for the callers that write an address alone | One more name in the closed list |
| B. `gateway.listen` widened to carry the figures | No new name | A setting named "listen" that writes queue figures; its literal form (`ip:port`, the way back to one `Listen` line) cannot carry them, so the name would have two shapes with different reach |
| C. Each setting written in turn by the page | No new write | Not atomic, up to five restarts: what the user ruled out |

- **The value**: JSON, as BL2's `{bind, port}` rides the same verb. Every field optional: **absent keeps the file's line**, `null` **removes it** (the default then applies), a value sets it. `bind` and `port` come **together or not at all**. At least one field. Another member, a non-object, a figure that is not a whole non-negative integer, one of `bind`/`port` alone, or no field is `gateway-setting-invalid`, nothing written.
- **The write**: `SetNodeSetting("gateway", value, expected)` and its `As` form, `configure` (a member of `pai`), one call under the `writing` lock, one action record (never the value). In order, nothing written before the last step:
  1. no `gateway.ini` is `gateway-not-installed` (no file created; on Windows, until GW8, always that);
  2. the value's shape;
  3. the address, when present and not the file's own choice: `judge_listen_choice`, its refusals named `bind` or `port` by their key;
  4. the figures present, in the table's order, each against its bounds (its own key, its value the argument);
  5. `expected` against the **section revision**, an opaque SHA-256 over the section's setting lines as they are (`gateway_cfg::SETTING_KEYS`): another is `Changed`;
  6. the address probe (`probe_bind_choice`), only when the address changes;
  7. the edited text written whole (every other byte kept, `rekey::write_whole`), so the keys land together or not at all;
  8. one try-restart of an active gateway (an inactive one stays stopped and runs the new settings at its next start).
  The first refusal is the answer, address before figures: the error shape (`Refusal`, the bff's 422 `{key, args, field}`) holds one, and the page checks the figures' bounds before it sends; a list would need a new error shape, which can wait. A value equal to the file's lines writes nothing and restarts nothing.
- **Today's `gateway.listen` writers**: `gateway.listen` stays, as a thin form of the `gateway` write (decided by the coordinator, 2026-12-11, open to the user): its `{bind, port}` form writes through the same path (its `expected` accepted as the listen revision or the section revision); its **literal form** is the only way back to a single `Listen` line (BL2) and keeps the figures' lines. `pai node set gateway [--bind <choice> --port <n>] [--in-flight|--queue-length|--queue-wait|--body-size|--affinity-ttl <n>|default] [--keepalive...]` sends the `gateway` write (`default` sends `null`); `pai node set gateway-listen` stays the address-only spelling. The bff: `PUT /api/settings/gateway` (`{"value": {...}, "expected": "<section revision>"}`, 204; 422 with `field`; 409 `node-setting-changed`; `gateway-not-installed`); `PUT /api/settings/gateway.listen` stays for callers of that shape.
- **How the gateway learns them: from its own file, at its start**, and a save **restarts a running gateway at once** (user). Alternatives weighed:

| Option | For | Against |
| --- | --- | --- |
| **A. `gateway.ini`, read at start; the save try-restarts an active gateway (chosen)** | The path `gateway.listen` already takes, end to end; the limits are a property of the gateway process, and a gateway on a balancer machine with no manager (step 14) still has its file; no resizing of live semaphores | A save cuts the requests in progress after the 5 s grace |
| B. A field of `GatewayConfig`'s `options`, applied live within 5 s | No restart for the figures | The semaphores resized live (tokio's `forget_permits` only takes free permits, so a shrink needs a debt), the connection cap too; an address change restarts anyway; two sources for one gateway's figures under step 14 |
| C. The file, read again on `SIGHUP` (`ExecReload=`) | No cut for the figures | B's live resizing again, plus a signal path the gateway has not got |

- **Skew**: an older gateway refuses a key it does not know, so a file saved by a newer manager stops an older gateway at its restart. `-core` and `-gateway` ship at one version; accepted, and named in the docs.
- **The read**: `NodeSettings` keeps the `gateway.listen` row (the address) and carries a **`gateway`** row while the gateway is installed: per figure the file's line (`value`) and the figure in use (`effective`), a `reason` (the first line the bounds refuse, keyed as its field), and the **section `revision`** the page's one Save sends. Not duplicating the address in the new row keeps one reading of it. The reply fields were additive (PROTOCOL not raised for them).
- **The web place**: Settings > Gateway carries the editable address, the figures and one Save; the Switch and the keys card keep their own actions; while the gateway runs, the Save says it restarts the gateway; the body size's hint names llama-server's 100 MiB (user). Hidden while the gateway is not installed (brief 62). Brief 68 holds the page.

**Trust boundaries.** The queue sits behind the key check, so while the node has keys only a key holder can occupy it; keyless on the network, anyone who reaches the port can hold `InFlight + QueueLength + 32` connections (the "No key, no header" warning covers that exposure; the figures are the administrator's). Writing the figures is `configure`, a member of `pai`, through the manager alone; the gateway reads them and writes nothing. The largest figures allow 1 TiB of bodies and about 512 MiB of waiting heads, far past any node's memory: the user's choice (2026-12-11), and the page shows the cost; file descriptors stay under `LimitNOFILE=8192`. Fails closed: a value out of bounds in the file stops the gateway with its line rather than running with a figure nobody chose.

Open: GQ6's `fe/briefs/api-contract.md` lines for the `gateway` row and route (the crate READMEs carry them, 78fdccd7).

Waiting until asked: a queue per model or per key, a priority between chat and embeddings, live changes without a restart (option B), a `Retry-After` computed from the queue.

### TCP keepalive on the gateway's sockets (GQ7, user 2026-12-12): built 2026-12-12 and 13 (GQ7a df2716e1, GQ7b 3f50120c, the page KA2a be527633, brief 77)

**User, 2026-12-12:** keepalive on the gateway's sockets, toward the clients and toward the backends, configurable, for when a firewall or a NAT sits between the components.

**The user's answers (2026-12-12), and how this design reads them.** Asked (a) one figure per direction or one for both, the user answered "One figure for both"; asked (c) whether the probe interval and count should be settings too, "Yes, four boxes per direction". The two pull apart. **The built design reads them as ONE shared set of four keepalive settings (on/off, idle time, probe interval, probe count), applied alike to the sockets the gateway accepts from clients and to the sockets it opens to backends.** That reading was put to the user as a question and is not recorded as confirmed (doubtful); the split per direction stays a recorded alternative below.

**Why.** No socket of the gateway, the bff or the manager set `SO_KEEPALIVE` before GQ7. The silences are real: the relay allows **3600 s with no byte from upstream** (a load, a long prefill, a non-streamed generation), and a client waits up to `QueueWait` for a place with nothing on its socket. A middlebox that forgets the idle flow meanwhile drops it silently (Azure Load Balancer's default, 4 min: https://learn.microsoft.com/en-us/azure/load-balancer/load-balancer-tcp-reset), and the answer never arrives. RFC 5382 REQ-5 asks a NAT to keep an established flow at least 2 h 4 min (https://www.rfc-editor.org/rfc/rfc5382.txt), but nothing makes a firewall follow it.

**The mechanism, checked.**
- Linux, tcp(7) (https://man7.org/linux/man-pages/man7/tcp.7.html): `SO_KEEPALIVE` turns it on; `TCP_KEEPIDLE` the idle seconds before the first probe, `TCP_KEEPINTVL` the seconds between probes, `TCP_KEEPCNT` the probes before the connection is dropped; the system defaults are 7200, 75 and 9. A probe that is answered makes the flow idle again, so the flow is refreshed every idle period; the interval and the count only time the death of a silent peer. The kernel accepts 1 to 32767 s for the idle time and the interval and 1 to 127 for the count, `EINVAL` past them (`include/net/tcp.h` `MAX_TCP_KEEPIDLE`, `MAX_TCP_KEEPINTVL`, `MAX_TCP_KEEPCNT`; `net/ipv4/tcp.c` `tcp_sock_set_keepidle`, `_keepintvl`, `_keepcnt`, https://github.com/torvalds/linux).
- Windows (https://learn.microsoft.com/en-us/windows/win32/winsock/sio-keepalive-vals): `SIO_KEEPALIVE_VALS` sets, per connection and **in one call**, `onoff`, `keepalivetime` and `keepaliveinterval`, **both in milliseconds**; defaults 2 h and 1 s. So the idle time and the interval are always written together (socket2 writes an unset one as 0 ms, `src/sys/windows.rs` `into_ms`, and its doc warns that unset parameters "may be overwritten with their default values"), so the gateway always passes both. The count is 10 and fixed from Vista, except through `TCP_KEEPCNT` (at most 255), which exists from Windows 10 1703 (https://learn.microsoft.com/en-us/windows/win32/winsock/ipproto-tcp-socket-options).
- macOS: the idle time is `TCP_KEEPALIVE` (socket2 0.6.5 `TcpKeepalive::with_time` doc, not checked on an Apple page); the gateway has no macOS package, so nothing more is needed.
- RFC 1122 4.2.3.6 (https://www.rfc-editor.org/rfc/rfc1122.txt): keepalive MUST be off by default and its interval MUST default to no less than two hours **in the TCP implementation**; an application may turn it on per connection and set the interval (it MUST be configurable). One unanswered probe MUST NOT count as a dead connection, which the default count of 3 respects; a count of 1 does not, and is allowed as the administrator's choice (below).
- **The library: `socket2` 0.6.5** (through tokio, and a direct dependency of `pai-core` for `bind.rs`), so no new crate. `SockRef::from(&tokio::net::TcpStream)` borrows the socket; `set_tcp_keepalive(&TcpKeepalive)` sets `SO_KEEPALIVE` and then `TCP_KEEPIDLE`/`TCP_KEEPINTVL`/`TCP_KEEPCNT` on Linux, `SIO_KEEPALIVE_VALS` and then `TCP_KEEPCNT` on Windows (`src/socket.rs` 2356, `src/sys/windows.rs` 811). `with_retries` and the read-backs need socket2's `all` feature (it only adds API).
- **What it does not reach.** A proxy that ends TCP (an HTTP reverse proxy, an L7 balancer, Open WebUI's own server in front of a browser) has its own idle timeout, which only bytes of the application refresh (Azure's page above, "Use application layer keepalives when the connection is proxied"). That is GW7b's stream keep-alive kind of work, not this one.

**(1) The four settings, one set for both directions.**

| Field | Key | Default | Bounds | Refusal key |
| --- | --- | --- | --- | --- |
| `keepalive` | `Keepalive` (`true` or `false`) | `true` | a boolean | `gateway-keepalive-invalid` |
| `keepaliveIdle` | `KeepaliveIdle` (whole seconds) | 30 | 10 to 7200 | `gateway-keepalive-idle-invalid` |
| `keepaliveInterval` | `KeepaliveInterval` (whole seconds) | 10 | 1 to 300 | `gateway-keepalive-interval-invalid` |
| `keepaliveCount` | `KeepaliveCount` (probes) | 3 | 1 to 127 | `gateway-keepalive-count-invalid` |

- **On/off as its own switch, not 0 folded into the idle time.** A switch turned off keeps the three figures, so turning it back on restores what the administrator tuned; with 0 for off, turning off erases the idle time. Its cost: the first boolean member of the `gateway` value (a non-boolean is `gateway-setting-invalid`), a `{value, effective}` of booleans in the row, and a word flag in `pai`.
- **Off** (`Keepalive = false`) sets nothing on the sockets: `SO_KEEPALIVE` stays off, as the OS ships it. The three figures are still judged on every save and at the gateway's start, so a file never holds a figure the gateway would refuse once switched on.
- **Shipped default: on, 30 s idle, 10 s interval, 3 probes** (a choice, not measured). 30 s is under every idle timeout found documented (Azure's 4 min, RFC 5382's 2 h 4 min); home routers and enterprise firewalls with shorter undocumented timeouts are a **guess**, and 30 s leaves them room. The cost is one empty segment and its ACK per idle connection per 30 s (an estimate, not measured: about 12 probes a second at worst at the default cap). With the defaults a silent peer is dropped about 60 s after its last byte (30 + 3 x 10): a client gone without a FIN frees its place and its upstream in about a minute instead of 3600 s, and a backend host that dies mid-prefill gives a 502 `upstream_failed` (which retries nothing: a request may have run) after about a minute instead of the 504 at 3600 s. Risk accepted: a path that loses every packet for longer than the probes last cuts a connection that would have lived (RFC 1122's first objection); the administrator raises the figures or switches it off.
- **The bounds, each justified.**
  - `KeepaliveIdle`, **10 to 7200 s**: inside the kernel's 1 to 32767 and Windows' millisecond field. Below 10 s no documented middlebox needs it (a judgement); 7200 s is both systems' default, so a higher figure is keepalive in name only.
  - `KeepaliveInterval`, **1 to 300 s**: 1 s is the kernel's minimum and Windows' default; 300 s is four times Linux's default of 75.
  - `KeepaliveCount`, **1 to 127**: Linux's own range (`MAX_TCP_KEEPCNT`), inside Windows' 255. 1 drops a connection on one lost probe, which RFC 1122 advises against; allowed as the administrator's choice, and the page's hint and the docs say so.
  - The longest dead-peer time the bounds allow, 7200 + 300 x 127 = 45 300 s (about 12.6 h), is the administrator's choice too.
- **Windows (GW8; type-checked until then)**: idle and interval go together in `SIO_KEEPALIVE_VALS`, in milliseconds, then the count by `TCP_KEEPCNT`. Before Windows 10 1703 (Windows Server 2016 is 1607) `TCP_KEEPCNT` does not exist: the set fails **after** the idle time and interval are applied, the gateway ignores the error, and **the count there is the system's fixed 10**. The docs say so; no log line (it would come once per connection).
- **Not set**: `TCP_USER_TIMEOUT` (it bounds unacknowledged data, the case the write stall already covers toward clients), and nothing on the listening socket itself (tcp(7) states inheritance by `accept` only for `TCP_USER_TIMEOUT`, so each accepted socket is set on its own, beside `TCP_NODELAY`).

**(2) Where they live: four members of the one `gateway` node setting, after `affinityTtl`.**

| Option | For | Against |
| --- | --- | --- |
| **A. One set of four for both directions, members of `gateway` (chosen, the user's answer as read above)** | One set of boxes; the `gateway` setting's whole path (one atomic write, one revision, the restart, the field-named refusals) is reused as GW5c reused it | A firewall on one side only cannot get its own figures |
| B. Two sets of four, `client*` and `backend*` (recorded alternative, the other reading of "per direction") | The paths differ: clients come from anywhere, backends are on loopback today and across a LAN firewall with step 14; one side off while the other is on | Eight members and eight boxes for one purpose |
| C. A separate setting `gateway.keepalive` | Its own Save | A second Save and a second restart on one page, which GQ2 ruled out (one Save for the gateway's settings) |

If the user later wants B, the shared keys stay as the default of both sides and `Client*` / `Backend*` keys override them, so no file written under A changes meaning (an outline, not designed).

As built: `gateway_cfg` judges the four keys (the boolean by `pai_core::ini::parse_bool`, `true` or `false` exactly) and they join `SETTING_KEYS`, so the section revision covers them; a row without the members (an older manager) decodes leniently as the defaults. In the gateway, `Limits.keepalive: Option<Keepalive>` (`None` when off) and `keepalive.rs` build one `socket2::TcpKeepalive` with all three values, set beside `set_nodelay` on every accepted socket and on the relay's sockets to backends; the probes' short sockets pass `None`. A failure to set an option is ignored, as `set_nodelay`'s is: it is not a security control, and failing the connection for it would turn a convenience into an outage. A save try-restarts an active gateway (the options are applied when a socket opens, so a live change would reach only new connections anyway). `pai node set gateway --keepalive on|off|default`, `--keepalive-idle`, `--keepalive-interval`, `--keepalive-count`; `pai node show` prints the four.

**(3) The bff's and the manager's own sockets: a follow-up, not in GQ7.** The manager has no TCP socket (D-Bus and the named pipe; `service.rs` only probes a bind). The bff serves the browser: its one long-lived answer, the log stream, already sends a heartbeat frame of its own (`logs.rs` `SseStream`), which refreshes any middlebox and any proxy, and a browser reopens an idle HTTP connection that was dropped without the user seeing it. Nothing needs it now; if asked, it is the same `keepalive.rs` function on `serve.rs`'s accepted sockets, with `bff.ini` keys. The step 14 links (node to director, TLS) should take a keepalive when built; noted, not designed here.

**Trust boundaries.** None crossed anew: no new socket, port, identity or caller; the settings are written only through the manager (`configure`, a member of `pai`), the gateway reads them from its file. An attacker on the client side gains nothing: a probe is answered by the peer's kernel, and a keyless client could already hold a connection; it now loses a vanished one sooner. A peer that answers probes but never sends a byte is not affected (the header timer and the 3600 s still bound it). What fails closed: a value out of bounds is refused by the manager (nothing written) and stops the gateway at start, as every key of the file.

**Question for the user** (recommendation first): (a) confirm the reading above: one set of four for both directions (recommended, built), or a set per direction (B). Open: GQ7d's `fe/briefs/api-contract.md` lines for the four members.

Waiting until asked: a set per direction (B); keepalive on the bff's listener and on the step 14 links (above); application-level keepalive bytes through proxies (GW7b's kind); `TCP_USER_TIMEOUT`.

### The request log

One JSON line per request when it ends, the refused ones included, written by a guard's `Drop`:
`{"event":"request","client","forwarded_by","user_agent","key","route","model","backend","retried","queued_ms","waited_ms","activated","status","stream","outcome","ms","first_byte_ms","prompt_tokens","completion_tokens"}`;
`key` the id (absent while the node has no key), `queued_ms` the time waiting for a place (present only when the request waited), `waited_ms` the time in the switch queue (GW7), `activated` the instance that was started while it waited (GW7), `outcome` `done`, `refused`, `wait-timeout` (the switch's wait, or the wait for a place), `client-closed` (499 when no status was sent), `upstream-error` or `shutdown`, unknown fields absent.

- Never the prompt, the reply, a key or a rejected key's text. `user_agent`, `model`, `route` cut at 256 characters; a 401 has no `model`, a 404 `model_not_found` names the requested one (cut). A client gone while its body is read is `client-closed`, 499, not a 400.
- Tokens from `usage` or `timings`: a JSON answer copied up to 1 MiB, in a stream the last `data:` event holding one, at most 1 MiB. Larger: absent.
- **Linux**: stderr, the journal, which stamps it (no time field); retention and rate limiting are journald's. **Windows** (GW8): the same line with `time` (UTC, RFC 3339) in
  `%ProgramData%\private-ai\logs\gateway\requests.log`, 10 MiB, then `.previous.log` (SI4's `FileActionLog`, moved to `pai-core`), the MSI's folder for SYSTEM, Administrators and the
  service's SID only: client addresses are personal data.
- **Client address**: the peer. Only (GW9) when the peer is in the options' `TrustedProxies` (addresses, CIDRs) and `ForwardedHeader` names **one** header (`X-Forwarded-For` or `Forwarded`, RFC 7239; a proxy
  may pass the other through from the client) the list is walked from the right over trusted addresses to the first that is not. Unparsable: the peer. Logged only, it decides nothing.

### Metrics (user, 2026-12-03)

Prefill and generation speed and the gateway's own state, the list open. **Prometheus text** (`GET /metrics`, `text/plain; version=0.0.4`,
https://prometheus.io/docs/instrumenting/exposition_formats/): read by every collector, OpenMetrics and OTLP included, and by eye. JSON was the other option: nothing scrapes it and
it has no type for a counter. Written by hand, no client library (`crates/gateway/src/metrics.rs`). Built from the relay's own copy of the answers: no scrape of the instances, whose `--metrics` is off by default.

**Where and who.** On the gateway's own listener, with an API key as every route while the node has one (`Authorization: Bearer`, which Prometheus sends). Every key may read it: the labels are the model names that `GET /v1/models` lists and
the instances. Rejected: no key on the loopback (any local account, and a proxy on the machine is the loopback too); a second listener (one more port for one route). A key only for metrics can wait for per-key rights.

| Metric (`pai_gateway_` before each) | Type | Labels |
| --- | --- | --- |
| `requests_total` | counter | `model`, `backend`, `route`, `status`, `outcome` |
| `prompt_tokens_processed_total`, `prompt_seconds_total` | counters | `model`, `backend` |
| `prompt_tokens_cached_total` | counter | `model`, `backend` |
| `generated_tokens_total`, `generation_steps_total`, `generation_seconds_total` | counters | `model`, `backend` |
| `draft_tokens_total`, `draft_tokens_accepted_total` | counters | `model`, `backend` |
| `untimed_prompt_tokens_total`, `untimed_generated_tokens_total` | counters | `model`, `backend` |
| `first_byte_seconds`, `request_seconds` | histograms | `model`, `backend` |
| `in_flight` | gauge | `backend` |
| `queued` (waiting for a place) | gauge | none |
| `backend_up` | gauge | `backend` |
| `failovers_total` (one per request whose line has `retried: true`) | counter | `model` |
| `config_age_seconds`, `build_info` | gauges | none, `version` |
| Not built: `waiting` (GW7's held requests) | gauge | `model` |
| Not built: `switches_total` (as the gateway saw them, GW7) | counter | `backend`, `outcome` |
| Not built: `switch_seconds` (first `closed` or `starting` seen to ready), `queue_wait_seconds` (GW7) | histograms | `backend` |
| Not built: `affinity_total` | counter | `result` (`hit`, `new`, `moved`) |

- **Rates are two counters**: prefill t/s is `rate(prompt_tokens_processed_total[w]) / rate(prompt_seconds_total[w])`, generation likewise, over any window and any sum of models or instances. Its numerator is `generation_steps_total`, `max(predicted_n - 1, 0)`: the
  first token is free (it comes from the prompt's last batch) and `predicted_ms` starts after it, as llama.cpp's own `predicted_per_second` counts (`server-common.h` 495-516). No average gauge: it cannot be
  re-aggregated. It is the rate while a request was being processed, summed over requests (two at once count both times), not the card's throughput; `rate(generated_tokens_total[w])` alone is the throughput.
- **v1.1.0 fields** (`server-common.cpp` 146-163, `server-common.h` 440-500): `timings` holds `prompt_n` (tokens processed, cache excluded), `prompt_ms`, `cache_n` (from the prompt cache), `predicted_n`, `predicted_ms`, and `draft_n`, `draft_n_accepted` only when
  a draft ran. So processed and cached are apart at the source, and cached tokens never enter the prefill rate. The prompt time starts when the slot starts the prompt, so queueing in the instance is in `first_byte_seconds`, not in the rate.
- **Where they are**: `/v1/chat/completions` and `/v1/completions`, streamed or not (`server-task.cpp` 400, 448, 509), and a streamed `/v1/responses` (713). A whole `/v1/responses`, embeddings and rerank carry `usage` only: counted in the `untimed_` pair (`cached_tokens` of
  `prompt_tokens_details` or `input_tokens_details` taken out and into the cached counter), never with a guessed time. So does **an engine that sends no `timings`** (any OpenAI-compatible one): tokens, requests, `first_byte_seconds` and `request_seconds`, no rates. No engine gets an estimate.
- **Cancelled requests** have no final chunk: counted in `requests_total` and the histograms, their tokens in no counter (a stated undercount).
- **`first_byte_seconds`** is the first body byte of the upstream answer that is not an SSE comment, from the request's arrival, streams only, less the switch wait (in `queue_wait_seconds`). For llama.cpp's chat the first chunk may be the role before a token: it is a first byte, named so.
- Buckets (choices): 0.1, 0.25, 0.5, 1, 2.5, 5, 10, 30, 60, 120, 300, 600 s.
- **Cardinality** (https://prometheus.io/docs/practices/naming/: every label combination is a series): only names the source's answer holds become labels. An unknown model, a 401, a 404 route are `model="", backend=""`, so a client cannot create a series. `route` is one of the
  relay's paths or empty. Never a key or its id, a client address, a User-Agent, a conversation, a prompt. A name or instance gone from the source keeps its series until the restart; model and backend are escaped by the text format's rule.
- In memory, zero at each start (a counter reset is what `rate()` expects). Keeping history is the collector's, or the observer's ("LV").
- **Adding one** is one row in one table in `gateway/metrics.rs` (name, type, help, labels), the rendering read from it; names are stable, a changed meaning takes a new name. The help texts are the collector's, literal in the code as the units' descriptions are (read by programs).
- Fed where the log line is written (the same guard), so a request is in both or in neither, **but for the scrape itself**: a request to `/metrics` (its 401 and 405 included) is in the log only (decided 2026-12-12, GW4m). Counting it would make every scrape move what the next one reads; the log keeps who scraped and who was refused. Rejected: counting it with `route=""` beside the refusals, which mixes the collector with the clients.
- A request that sent no status (the gateway's shutdown) is `status="0"`, where its log line has no `status`; a client that left is 499, as in the log.
- Token counts (`usage`'s and the `timings`' `_n` fields) are read only as JSON integers: a count written otherwise (`5.0`, `-3`, `1e30`) is absent, from the log as from the counters (decided 2026-12-12). Only the `*_ms` timings are read as floats, and one that is negative or not finite moves no counter (a counter only grows; a lying backend must not make one fall or print `inf`).
- `/metrics` follows the order of the checks as every route: 503 before the first answer, then the key. `backend_up` has a series per `running` backend of the installed answer; `in_flight` one per backend that ever held a place, gone ones kept until the restart as the other series.

### The routing synopsis for the web UI (GS111, `PLAN.md` step 39, user 2026-12-18): built 2026-12-18 (GS111g1 and GS111g2 9c45c537, GS111b1 f75b74a9, GS111a 45a73599, GS111b 2b924a35)

The user (2026-12-18): Settings > Gateway shows each path the gateway offers, the models on it and the instances that
serve them, "in near real time" (`fe/briefs/111-gateway-synopsis.md`, `111b-gateway-synopsis-live.md`). The user was
away and asked the team to decide: every choice below is the architect's, to be reviewed.

**What exists.** The verdict lives only in the gateway's memory: `Table` (the source's answer and the health per row,
`crates/gateway/src/lib.rs`), `Table::routable` and `Shared::listed` (what `GET /v1/models` lists), `probe::Health`
(`Class` unknown, up, down; the names of the last good probe). The manager knows what each instance should serve and its
state, never up, down or listed. `/metrics` has `backend_up` only, behind a key. The bff reaches the gateway today only
through the manager (the unit and the keys: `crates/bff/src/node.rs`); it holds no API key. The bff already reads one
local service over a unix socket with the pipe's framing: the observer (`crates/bff/src/observer.rs` `converse`).

**Options for how the bff gets the table.**

| | **(a) A local admin socket on the gateway (taken)** | (b) The gateway pushes to the manager | (c) The manager probes itself | (d) A keyless loopback TCP listener | (e) The client listener, with a key |
| --- | --- | --- | --- | --- | --- |
| Shape | `/run/private-ai-gateway/admin.sock`, one request, one frame | a new verb, the manager keeps the last table, the bff reads it `As` | the manager joins `GatewayConfig` with its own `/v1/models` probes | one more port, a route with no key | the bff calls `/metrics` or a new route with a key |
| Verdict | the gateway's own, the same function `/v1/models` uses | the gateway's, one push old | a second verdict that can disagree with the gateway's | the gateway's | the gateway's |
| Cost | one listener task, a unit line, a bff client that exists (`converse`) | a protocol bump, both transports, state in a manager that keeps none | HTTP from root, a second probe loop; rejected already for the gateway itself ("The service", option C) | rejected for metrics ("Metrics": any local account, a local proxy is the loopback too) | the bff holding a key, which the keys' design never gives it |
| Later (director) | the bff on the gateway's machine only; with step 14 the director relays it | carries over | carries over | | |

(a) is the smallest that gives the gateway's own verdict. Step 14 (a gateway on another machine) can wait: then the
director, which already pulls from it, relays the same answer.

**The socket.**
- `/run/private-ai-gateway/admin.sock`, created by the gateway itself before it serves; the unit gains
  `RuntimeDirectory=private-ai-gateway` (mode 0755 by default, owned by `User=`, removed when the unit stops:
  [systemd.exec(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html)). A file left at the path
  is removed first. The path is injectable for tests (a parameter of `serve_set`'s caller, as the observer's is the bff's).
- **Not a systemd `.socket` unit**: a listening socket unit starts its service on incoming traffic
  ([systemd.socket(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.socket.html)), so the bff's poll
  would start a gateway the administrator switched off.
- **Mode 0666, the gate is the peer's uid.** Connecting needs write permission on the socket
  ([unix(7)](https://man7.org/linux/man-pages/man7/unix.7.html)); a group gate would need the gateway to chown to
  `private-ai-bff` (a capability it does not have) or the bff unit to name the gateway's group as
  `SupplementaryGroups=` (a group that exists only while `-gateway` is installed; preference: never tie the bff's start
  to another package). So every connection is checked with `SO_PEERCRED` (unix(7): the credentials at `connect`): served
  only when the uid is `private-ai-bff`'s (looked up at each connection, as `is_bff_uid`) and not 0; else closed with no
  frame. An unknown bff account refuses everyone (fails closed).
- **Framing**: the manager pipe's (u32 little-endian length, JSON, `pai_core::client::pipe::{read_frame, write_frame}`).
  One request frame of at most 1 KiB, `{"read": "routes"}`, read within 2 s; one answer frame carrying `"done": true`;
  then the close. At most 4 connections served at once, a fifth closed at accept. Errors are one frame
  `{"error": <word>, "done": true}`: `not-ready` (no answer from the source since the start), `unknown-read`. No
  version field: the bff and the gateway ship at one framework version; an older gateway has no socket and reads as
  unreachable.
- **The answer**, built under one table lock (as `listed`), from the last pull and the last probes, no probe of its own:

```json
{"done": true,
 "paths": [{"path": "/v1", "endpoints": ["/v1/chat/completions", "/v1/completions", "/v1/responses",
                                          "/v1/embeddings", "/v1/rerank", "/v1/models"]}],
 "available": ["Qwen3-Embedding-0.6B-Q8_0", "Swift-Qwen4-35B-A3B-Q8_K_XL"],
 "backends": [{"name": "strata-0f902a3d", "state": "running", "health": "up",
               "models": [{"name": "Swift-Qwen4-35B-A3B-Q8_K_XL", "listed": true, "routed": true}]}]}
```

  `endpoints`: `RELAY_ROUTES` then `MODELS_ROUTE` (`router.rs`), the path `/v1` a constant beside them, never a copy.
  `available`: `Shared::listed()`, exactly what `GET /v1/models` lists now. Per row of the source's answer, every state:
  `state` the source's word; `health` the `Class` of the row's health at the row's address, `unknown` when there is
  none or it is at another address; per model the source names for the row, `listed` (up, and its last good probe lists
  the name) and `routed` (the name is in `Table::routable`). Never an address, a key, a hash, `keyless`, the revision,
  ranks, load, affinity or metrics.

**The bff: `GET /api/gateway/routes`.** A peeked read (the idle deadline does not move), one bound for the whole read,
`MANAGER_TIMEOUT` (5 s):
1. No session: 401 `session-required`, nothing asked.
2. The socket (2 s, through `observer::converse` or a copy of its gather with one frame): no socket, a refused or
   closed connect, the bound passed, or `not-ready`: 503 `gateway-unreachable` (new key). Any other error frame or an
   answer of another shape: 502 `client-other`.
3. The manager's `instances()` as the bff's own account (`connect(None)`, the read `GET /api/instances` uses): its
   failures as that route maps them (503 `client-unavailable`, 502 `client-other`; the bound passed, as the other reads).
4. The join, by the row name: `pai_core::gateway_cfg` gains `row_name(engine, id)` and `row_of(name) -> (engine, id)`,
   the two prefixes beside `STRATA_ROW_PREFIX` (the manager's private `ROW_PREFIX` moves there, and `gateway.rs` names
   rows through `row_name`), so naming and parsing are one rule. A row whose name does not parse or whose id the manager
   no longer lists is left out (gone within the last pull). Each instance: `id`, `engine`, `label` and `port` from the
   manager's row, as `GET /api/instances` gives them; `state` the gateway's word in the instance list's words
   (`running` `active`, `stopped` `inactive`, `starting` `activating`, `stopping` `deactivating`, `failed` `failed`);
   `health`, `listed`, `routed` from the gateway. `models`: every name a kept row names, once, in name order, each with
   `available` (in the gateway's `available`) and its instances, llama.cpp rows first, then the others, each in the
   manager's row order.

The designer's shape is adopted as is. Two amendments to brief 111 section 2: **no 403** (the read asks no `As` verb:
the data is what `GET /api/instances` and `GET /api/gateway/enabled` already show a session, and neither re-checks
`pai`; a user removed from `pai` keeps it until the session's idle deadline, as on those pages), and **422
`gateway-not-installed` only on Windows** (no gateway package there; the route asks nothing). On Linux a gateway not
installed and one stopped look alike to the socket, so both are 503 `gateway-unreachable`; the page knows installed
and running from the unit's read, which it polls anyway and which gates this one (GS111.2). The fe's 403 and 422
branches stay, harmless.

**The state's source.** The gateway's copy (at most one pull, 5 s, behind the manager), not a `Status` call per
instance: the line and the verdict then come from one snapshot, so the page never reads "Running" beside a verdict made
while the instance was stopped, and a poll costs one manager call, not one per instance. A start shows within the pull
plus the probe the pull triggers at once (`due_rows`), as GS111.21 states.

**No protocol change**: the manager's `PROTOCOL` stays 25; `GatewayConfig` is unchanged. The socket is the gateway's
own interface, not the manager's. **No DATA-MODEL change**: no entity, id or file; the socket is a runtime endpoint
under `/run`, removed at the unit's stop.

**Trust and failure** (the row in "Trust boundaries" below): a local account other than the bff gets a closed
connection; a flood of connects costs the gateway an accept and a close each, at most 4 served at once, on a task
apart from the client listeners and the driver; the table lock is held as long as `GET /v1/models` holds it. A
compromised bff learns nothing the manager's open reads do not give it. A compromised gateway can show a false
synopsis, which is less than the misrouting it can already do. The gateway down, stopping or not yet answered:
503, the page keeps the last list and its stale line (GS111.18).

**Slices (each test first, in order): all built 2026-12-18, the commits in the heading.**
- **GS111g1, the table's synopsis** (`pai-core`, `pai-gateway`, `pai-manager` for the prefix move): `row_name` and
  `row_of`; `Shared::synopsis()` answering the JSON above. Done when unit tests show: `not-ready` before the first
  answer; a running row up and listing the name is `listed` and `routed` and the name is `available`; the same row up
  without the name (the rename) is `listed: false`, `routed: false`; before its first probe `unknown`; after two failed
  probes `down`; a stopped row `unknown` with its names; a row at a new address `unknown`; `available` equals what
  `GET /v1/models` lists in every case; the endpoints equal `RELAY_ROUTES` plus `MODELS_ROUTE`; no `address` or key in
  the text. The manager's gateway tests stay green with the moved prefix.
- **GS111g2, the socket** (`pai-gateway`, `xtask` unit): served beside the driver at an injected path; the peer rule a
  pure function (`admits(peer, bff)`: equal and not root; an unknown bff refuses). Done when: a test connecting as its
  own uid (injected as the bff's) gets the answer frame; another uid injected gets a close with no frame; `unknown-read`
  for another request; a stale file at the path is replaced; the socket's mode is 0666; the fifth concurrent
  connection is closed; the unit text has `RuntimeDirectory=private-ai-gateway` (`system_files.rs` test).
- **GS111b1, the bff route** (`pai-bff`), with a test socket thread and the fake manager: 401 without a session and
  nothing asked; 200 with the join (label, port, engine, state mapped, llama.cpp rows first, an unknown id left out,
  `available` from the gateway); 503 `gateway-unreachable` for no socket and for `not-ready`; 502 `client-other` for a
  bad frame; the manager down, 503 `client-unavailable`; the read leaves the idle deadline where it was; Windows 422
  `gateway-not-installed` type-checked.
- **GS111a, GS111b**: the web UI as the briefs say, against the route (the fe's type guard ignores extra fields).
- Docs after: `crates/bff/README.md` (the route), `fe/briefs/api-contract.md`, `crates/README.md` "The gateway" (the
  socket), the drawn views (a socket from the bff to the gateway).

### Trust boundaries

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Client to gateway | The API key, plain HTTP; nobody while the node has no key ("No key, no header") | On the wire: read prompts and keys. With a key: use every model, evict idle ones by autoload, make the manager switch between marked instances (GW6), hold `InFlight` places and the queue | 401 |
| Gateway to a backend | The address the source gave | A lying server sees prompts, never a key; on another node's wire, prompts in clear until step 14 decides | 502 |
| Gateway to the manager | Its OS account (`is_gateway`) | A compromised gateway: read hashes, addresses, prompts in flight; ask for marked instances, decided by the manager; no administrator right, no other call | `NotAuthorized`; no first answer: 503 |
| Gateway to the director (step 14) | mTLS, the gateway's own certificate | The same; the director can send clients' prompts anywhere, as it governs the nodes | handshake refused |
| bff to the gateway's admin socket (GS111) | `SO_PEERCRED`: the peer's uid is `private-ai-bff`'s, not root | Another local account: a connect closed with no frame. A compromised bff: the names, states and health the instance list already shows. A compromised gateway: a false synopsis (it can misroute anyway) | the peer closed; an unknown bff uid refuses every peer; no answer from the source yet is `not-ready` |
| Administrator to keys | The session or polkit / the pipe token, group `pai` | Create keys, recorded with their name | refused, recorded |
| Client to an instance's own port | **Nobody** (the user's decision) | Everything: the gateway is a gate only for instances on `127.0.0.1`, or behind a firewall for other nodes | no |

### Slices (each test first)

Built: GW1 to GW5h and GW4m (above). Open, every one doable before the director:

- **GW6a, the two keys** and their verbs, `pai instance group` and `gateway-start`, the boot rule, `startable` and `group` in the rows (the rows already carry `group` null and `startable` false). Done when: a non-member is refused; an unmarked stopped instance is not startable; a second boot member is refused.
- **GW6b, the `Switcher`**, pure over a clock, the service seam and a `/slots` seam: a table test per state and exit above. Done when: an unmarked or ungrouped instance is never started or stopped; stay, drain limit, its 60 s and the cooling hold; the oldest want by the manager's clock wins; a lying `in_flight` of 0 with a busy slot
  does not stop; a silent session ends a drain; a failed start brings the others back once; a person's stop wins; the target's start is asked only after the others are inactive.
- **GW6c, `EngineSync` on both transports**, the thread, the action record. Done when: refused to anyone but the gateway; a write during a switch is not blocked; an oversized or malformed report is refused and changes nothing.
- **GW7a, the gateway obeys**: the sync loop, holding, `closed`, the verdicts, the caps, the held requests against the queue's places. Done when, with a stub manager: ten waiters make one want; no request reaches a closed backend and its epoch is reported only then; a `refused` is 503 with `Retry-After`; a client that leaves ends its want; the manager gone reopens after 15 s; the embedding answers throughout.
- **GW7b, the stream's keep-alive**, the log fields and the switch metrics. Then the real run on this node: `llm` and a second LLM in one group, the user's go-ahead.
- **GW8, Windows**: service, file log, MSI, the pipe's SDDL for its SID. Type-checked, then CI.
- **GW9, options and tags**: trusted proxies in the manager's record; `tag:<tag>` and `tags` in the list, `model` replaced in its span.
- **GW10, the web UI** for groups and the start mark (the keys card and the gateway's state are built: GK1, GK2, NS7; designer's brief first).
- With step 14: `Source = director`, the certificate, the disk cache, `<name>@<node>`.

Waiting until asked: a metrics-only key, foreign servers and their keys and TLS, TLS for clients, expiry, per-key models, quotas, weights, per-backend concurrency, macOS.

**Decisions.** None open but GQ7's reading. The user (2026-12-03): only instances marked `GatewayStart`, off until set; 300 s and 120 s fixed; the manager decides. The step 14 lines are proposals for that step.

## Default TCP ports (`PLAN.md` step 10 item 13e, user 2026-12-03): built 2026-12-03 (b9349c21, P1 to P4)

| Port | Who | Where it is set |
|---|---|---|
| 23600 | the gateway | `gateway.ini` `[Gateway] Port` (beside `Bind`; an earlier `Listen` until converted) |
| 23601 | the web UI | `bff.ini` `[Bff] Port` (beside `Bind`; an earlier `Listen` until converted) |
| 23602 | the director (its store and renewal listener, step 14) | its own file |
| 23603 | the node channel (step 14) | `manager.ini` |
| 23604 | monitoring, if it needs one (13d) | its own file |
| 23605 to 23619 | kept for components to come; never proposed by default, but not refused | |
| 23620 to 23699 | the engines' instances, one range whatever the engine | `manager.ini` `[Node] EnginePorts` |

23547 to 23999 is unassigned at IANA (https://www.iana.org/assignments/service-names-port-numbers/, read 2026-12-03), below Linux's ephemeral range (32768 to 60999 here, `ip_local_port_range`) and Windows' (49152 to 65535:
https://learn.microsoft.com/troubleshoot/windows-server/networking/default-dynamic-port-range-tcpip-chang). Windows can also exclude ranges (Hyper-V, WinNAT): a bind there fails whatever we choose, `netsh int ipv4 show excludedportrange tcp` shows them, the files move the port. Nothing is reserved by us.

**Only new installs and new instances take them. An upgrade moves nothing**, by construction and not by a migration.

### The engines' range

- **`[Node] EnginePorts = 23620-23699`** in `manager.ini` (written through the manager since NS, `node.engine-ports`): two decimal ports joined by `-`, spaces around them allowed, 1024 <= first <= last <= 65535 (an instance has no capability for less). No key or no file: 23620-23699. Parsed in `node_config`, read at each create, so no restart.
- **A value that does not parse, or a `manager.ini` that cannot be read, refuses the proposal** (`engine-ports-invalid`, the value; `Io`), and only that: nothing else reads the key, an explicit port still works, and a fallback would open a port the administrator did not choose.
- **The proposal** (`proposed_port`, `CreateInstance` with no port): the range's lowest port that no instance of the record holds and no component's file holds (`bff_cfg::listen`, `gateway_cfg::listen`; the director's and the node channel's join with step 14). Range full: `no-free-port`, its two values kept, its text
  naming the range and the key. Nothing is probed on the machine: a stopped program's port cannot be seen, and a busy one is the launch's own error.
- **An explicit port** outside the range is allowed (`PORT`'s rule, 1 to 65535). **A component's port is refused whatever the address** (`AddressInUse` naming the service) on an explicit create and on `SetInstanceAddress`: by address alone, 192.168.1.5:23601 beside a bff on 127.0.0.1:23601 would pass and break when the bff moves
  to `0.0.0.0`. A server file's save keeps the address rule, and an instance already there is not judged until its address is set again.

### Engine's own default, the shipped instance, macOS

`server_cfg::DEFAULT_PORT` stays **9931**: it is llama-server's own, what a launch with no `--port` binds, and it must track the engine. It still applies to an instance whose record and profile name no port (a migrated one), and to macOS, where `pai` runs llama-server with the user's `server.ini` and there is no manager.
The shipped `instances.ini` (both OSes' defaults) has `Port = 23620`; it is copied only when missing, and the re-key keeps `Port`, so only a new engine install takes it.

### The web UI's default, and the upgrade

No package ships `bff.ini`, so changing `DEFAULT_LISTEN` would move every install with no `Listen`.

| Option | Cost |
|---|---|
| A. Change the code default, say so in the notes | Breaks bookmarks, proxies and firewalls: against the user's word |
| B. Change the code default, and on upgrade write `Listen = 127.0.0.1:8590` where it is missing | Scripts that judge an INI and the old version, three times (deb, rpm, MSI custom action); one that fails moves the service |
| **C. Keep the code default 8590 for a file with no `Listen`; a first install writes `bff.ini` (chosen)** | The default lives in what is installed; a file deleted by hand is 8590 again (on Windows, until a repair restores it with 23601). One that fails keeps the old port |

C. `bff_cfg::DEFAULT_LISTEN` keeps 8590, its comment saying why; `INSTALL_LISTEN` 127.0.0.1:23601 is what the packages write, only when there is no `bff.ini` (and what an empty `web.listen` save writes):
- **deb**: postinst, `configure` with an empty `$2`, before the start. **rpm**: `%post` with `$1 -eq 1`. A `bff.ini` already there (a removal keeps it) is not touched. The deb purge removes it (a config file its script made); rpm has no purge and keeps it.
- **MSI**: a file component, `NeverOverwrite`, `Permanent`, `Condition="NOT Installed AND NOT WIX_UPGRADE_DETECTED"` (an upgrade writes nothing; the component is not Transitive, so once installed a repair restores a deleted file with 23601, and `NeverOverwrite` alone protects an existing one), with a DACL of its own: SYSTEM and Administrators full, `ALL SERVICES` **and Users read**. Users have no ACE on `config\`, so without it the file's mere existence breaks `pai web` and the
  Start Menu for everyone (`web-unreadable-bff`); the file holds an address and a public client id, no secret. A path known is opened without list rights (bypass traverse). To be confirmed in CI, as a user (not checked in this pass).
- **The gateway** was never released before the range: `gateway_cfg::DEFAULT_LISTEN` and the shipped `gateway.ini` say 23600.

Nothing else learns a port: the shortcuts and the desktop file run `pai web`, which reads `bff.ini`; `opencode.json` is built from the instance's address; no package opens a firewall.

### Slices (test first)

Built: P1 `node_config::engine_ports`, P2 the manager's proposal and refusals, P3 the shipped defaults (each pinned by a test: `instances.ini` 23620, `gateway.ini` 23600, `DEFAULT_LISTEN` 8590, `DEFAULT_PORT` 9931, they are promises), P4 the first install's `bff.ini` (b9349c21); P5 the web UI's `instance-new-note` names no number ("the node's engine range"); P6 the docs.

## Settings for PAI's own components (`PLAN.md` step 13f, user 2026-12-04): built (NS1 42d9be94 to NS7c 9982f41f, 2026-12-04 to 2026-12-10); NS6 amended 2026-12-10; the Windows save of `node.models-dir` built, green in CI (NS6w below)

The web UI's Settings menu sets the framework's own files, not the engines': Network (the web UI's address in `bff.ini` `[Bff]`, the
gateway's in `gateway.ini` `[Gateway]`, the engines' range `manager.ini` `[Node] EnginePorts`), System (`manager.ini` `[Node] ModelsDir`)
and Gateway (on or off, and its API keys). A move of the web UI asks for confirmation, restarts the web service and shows a link to the
new address (user, 2026-12-04).

**Scope: this machine only** (user, 2026-12-04). Settings > Gateway and the node settings act on the components of the machine whose
manager answers: its own `bff.ini`, `gateway.ini`, `manager.ini` and units. The manager manages only its local gateway; a gateway or web UI
on another host is managed by that host's own manager, and across hosts by the director (step 14, Part 2 "Scope: PAI's components on
every enrolled host").

### The files, their readers, and why the manager writes them

- **The three files are root's.** `bff.ini` is written once by a first install (deb postinst, rpm `%post`, MSI `BffConfigFile` with its
  own DACL: SYSTEM and Administrators full, Users and `ALL SERVICES` read) and holds the bff's address (`[Bff] Bind` and `Port`, an
  earlier `Listen` converted: "Bind addresses as a choice, and a dynamic port"), `[Bff] Hosts` and `[Hf] ClientId`; the bff reads it at
  its start only. `gateway.ini` is the `-gateway` package's conffile; `gateway_cfg::parse` refuses any key it does not know, and
  `Source` takes `manager` alone until step 14. `manager.ini` is shipped by nobody; `[Node]` holds `ModelsDir` and `EnginePorts`.
- **Readers.** `EnginePorts` is read at each create (`proposed_port`); `ModelsDir` by the manager at each use (below, NS6); the bff and
  the gateway read their address at their start. The address checks judge both services' files (`check_binding`, `proposed_port`,
  `AddressInUse` naming `private-ai-bff` or `private-ai-gateway`).
- **Why not `ReadFile`/`WriteFile`.** Those resolve names in `paths::engine_config_dir()` only, and their temp-plus-`rename` write would
  give `bff.ini` on Windows the folder's inherited DACL, dropping the Users read `pai web` needs.

| Option | For | Against |
| --- | --- | --- |
| A. Serve the three files through `ReadFile`/`WriteFileIf` (whole text) | No new verb; compare-and-swap exists | Each client builds INI text; every rule of each file's grammar must be judged on a whole-file write; a restart is a side effect a file write cannot express; `file_path` grows into a second folder |
| **B. Typed verbs over a closed list of settings (chosen)** | The manager edits one key line (`ini::text::set_key`, comments kept), knows what each change needs (a probe, a restart), and logs the setting by name | A new verb pair and a protocol step |
| C. The bff gets write rights on `bff.ini` | No manager change | The bff, the one service facing the network, writes a root file and can no longer be the account that "writes no file"; Windows ACL change; nothing for `gateway.ini` or `manager.ini` |

**B.** The bff stays without rights; the manager stays the one writer, as for every other file.

- **`NodeSettings() -> json`**, no `As` form, no right asked: addresses, ports and a path are not secrets, and the route is behind a
  session anyway (`/api/version`'s precedent). Per setting: the value as the file writes it (or `null`), the effective value and the
  keyed reason when the file's value is refused (`node-models-dir-refused`, `engine-ports-invalid`, an unreadable or unparsable file);
  plus `gateway: {installed, enabled, state}` (state as `InstanceState`'s words; Windows `installed: false` until GW8) and
  `gatewaySource` (read only: `manager`).
- **`SetNodeSetting(s key, s value, s expected) -> json`** and **`SetNodeSettingAs(s principal, ...)`**. `key` is one of a closed list,
  each bound to one file, section and key in the manager, never taken from the caller:

  | Setting | File, key | Applied by | Check (keys in `checks.rs`, texts in `cli.toml` and `en_US.json`) |
  | --- | --- | --- | --- |
  | `web.listen` | `bff.ini` `[Bff] Bind` and `Port` (or the literal `Listen`) | the manager restarts `private-ai-bff` after a grace ("Moving the web UI") | the address rule, the port rule, the probe |
  | `gateway.listen` | `gateway.ini` `[Gateway] Bind` and `Port` (or the literal `Listen`) | `try-restart` of `private-ai-gateway` (a stopped one stays stopped) | the same; refused `gateway-not-installed` when there is no `gateway.ini` (no file is written for an absent package) |
  | `node.engine-ports` | `manager.ini` `[Node] EnginePorts` | nothing: read at the next create | `node_config::engine_ports`; the range may not hold the bff's or the gateway's port (`engine-ports-hold-component`, range, service, port); instances outside the new range stay where they are |
  | `node.models-dir` | `manager.ini` `[Node] ModelsDir` | nothing restarts: the manager's next listing, download, adoption and file delete read it; no running instance uses it | "NS6 as designed on what NS4, NS5 and CM built" below |

  `expected` is the value the page read (the file's value, empty for none): another value now is `Changed`, nothing written, so two
  administrators do not overwrite each other blind. An empty `value` removes the line (`ini::text::remove_key`), the default then
  applying; `web.listen` is the exception: its empty value writes the install's address (NS5 below). A missing section is appended;
  `set_key` collapses a key repeated in the section onto its first line, so the manager's readers (first line) and the bff's (last line)
  agree after any save.
- **`SetGatewayEnabled(b on)`** and **`SetGatewayEnabledAs(s principal, b on)`**: on is `ResetFailedUnit`, `EnableUnitFiles`, `Reload`,
  `StartUnit` (a unit `failed` by the start limit after a bad file starts again); off is `StopUnit`, `DisableUnitFiles`, `Reload`
  (systemd's D-Bus API). Not installed (`LoadState` `not-found`): `gateway-not-installed`. systemd answers `NoSuchUnit`
  (`Unit ... not loaded.`) for a unit it has unloaded, where the switch's reset has nothing to reset, and such a step answers ok;
  the stop needs no such exception (`StopUnit` loads the unit from its file; its `NoSuchUnit` is the not-installed case the state
  refusal catches first), and every other step error still ends the sequence. The answer is the new state;
  a start that fails is the unit's `failed`, which the page shows with the journal's name.
- **Gate**: `configure`, as every write: polkit `org.privateai.manager.configure` for a desktop caller (`pai` members, `auth_self_keep`),
  the `pai` token on Windows, and for `As` the bff's account vouching for a current `pai` member ("Acting for a signed-in user"). Every
  call, done or refused, is an action record (`set_node_setting`, the setting's name as target; `set_gateway_enabled`), never the value of
  a refused address beyond what the key's text shows. `is_gateway` is refused first, as everywhere.
- **Seam**: `ComponentControl` (`restart`, `try_restart`, `state`, `enabled`, and the gateway's switch calls) over a closed
  `enum Component { Bff, Gateway }` mapping to `private-ai-bff.service` / `private-ai-gateway.service` and the SCM names
  `private-ai-bff` / `private-ai-gateway`. `ServiceControl` stays instance-only, so no instance verb can be pointed at a framework unit,
  and no unit name ever comes from a caller.
- **Protocol**: `SetNodeSetting(As)` and `NodeSettings` are protocol 9; `SetGatewayEnabled(As)` protocol 10. `web.listen` and
  `node.models-dir` are keys of the same verb, no step of their own.

### The checks of an address

One function in `pai-core` (`checks::component_listen`), used by the manager, so the CLI and the web are judged alike:

1. `ip:port`, never a host name; else `node-listen-invalid`.
2. Port 1024 to 65535: neither service has a capability (both units: `CapabilityBoundingSet=`); else `node-listen-invalid`.
3. Not inside the engines' range (`node-port-in-engine-range`, port, range); a file already holding such a port by hand is still read,
   only a save refuses it.
4. Not the other component's port, not any instance's port in `instances.ini`, whatever the address (13e's rule): `AddressInUse` naming
   the holder (the instance by its display name, or the service).
5. **The probe**, by the manager, before writing: bind a TCP listener on the new address and close it at once. When the new port is the
   port the component holds (its effective address, `listen_at`, not the file's line: a file with no line has the component on its
   default), bind the new IP on port 0 instead: on Linux a listening `127.0.0.1:23601` makes a bind of `0.0.0.0:23601` fail, and the
   holder is the component itself. A failure is `node-listen-unavailable` (the address). It is racy and says nothing about whether the
   administrator's browser can reach the address; it catches the likely mistakes (a typed IP, a busy port) before the web UI goes away.

Rejected: probing nothing (as instance ports do). An instance that fails to bind shows its failure on the page that started it; the web
UI that fails to bind has no page left to show it on.

### Moving the web UI (`web.listen`)

| Option for the restart | For | Against |
| --- | --- | --- |
| **A. The manager restarts the bff after a grace (chosen)** | One call; the same on systemd and the SCM; the CLI's `pai node set web-listen` uses it as is | A fixed 2 s wait in production code; the manager restarts one more fixed unit, which it already may as root |
| B. The bff exits on its own after the answer drains, the unit restarting it (`RestartForceExitStatus=`, systemd.service(5)) | No timer: the drain decides | On Windows the SCM runs failure actions on a clean stop only with `FailureActionsOnNonCrashFailures`, so it needs a crash or a new MSI flag; the CLI's change would still need a restart from someone |
| C. The fe asks for the restart in a second call | Explicit | The second call can be lost (tab closed): the file says one address and the service listens at another until a reboot |

The order, each step's failure leaving the earlier ones as they were: the fe's confirmation names the new address; the bff calls
`SetNodeSettingAs(user, "web.listen", value, expected)`; the manager judges, writes `bff.ini` under `writing`, records the action,
**answers**, and only then schedules the restart; the bff answers the browser 200 `{url}` within the grace; the old process drains
(`with_graceful_shutdown` on SIGTERM, the SCM stop feeding the same future) and the new one binds the new address. Sessions are in
memory, so the administrator signs in again at the link.

### NS5 as designed on what NS4 built (amended 2026-12-10)

Built: NS5a and NS5c 08c6bf8e, NS5b edcc3c84, NS5d 3865866f. Where this differs from "Moving the web UI" above, this holds. The user's
decisions of 2026-12-04 stand: a probe before the write, no automatic rollback, the way back `pai node set web-listen` on the machine,
`pai` members.

**1. The default: the empty value writes the install's address.**

| Option | For | Against |
| --- | --- | --- |
| A. `DEFAULT_LISTEN` becomes 23601 | One constant | Moves every install that has no address line (installed before P4, then upgraded: P4 writes `bff.ini` only on a first install), against the user's "an upgrade moves nothing" (2026-12-03) |
| **B. `bff_cfg::DEFAULT_LISTEN` stays 127.0.0.1:8590 for a file with no line; `bff_cfg::INSTALL_LISTEN` (127.0.0.1:23601, xtask importing it) is what an empty `web.listen` save writes, judged and probed as that value; `GET /api/settings` and `pai node show` give it as the default (chosen)** | Nothing moves on an upgrade. "Default" means what a fresh install listens on. One constant serves the packages, the manager, the bff and `pai` | `web.listen` is the one setting whose empty value writes a line. A file with no line shows effective 8590 beside the default 23601, which is true: Default would move it |
| C. Keep both as they are | No change | Default moves a fresh install to 8590, a port nothing else names any more |

**2. The manager's write and the restart.** `set_web_listen(value, expected)`, under `writing`: read `bff.ini` (missing is `""`,
unreadable is `Io`); an empty value becomes `INSTALL_LISTEN`; judge it with `component_listen` (outside `[Node] EnginePorts`, not the
gateway's effective port, `gateway_cfg::DEFAULT_LISTEN` 23600 when there is no `gateway.ini`, not any instance's port); the line
differs from `expected`: `Changed`; the value equals the line: `Ok`, nothing written or restarted; the probe; write the one line
(`node_settings::apply` over `write_whole` on Linux, mode and owner kept, 0644 root for a new file; on Windows `ReplaceFileW`, or for a
missing file a create with the MSI's SDDL); leave `writing`, record the action (`set_node_setting`, target `web.listen`, never the
value), schedule the restart, return `Ok`.

**The restart is scheduled, not run**: a thread sleeps the grace (`COMPONENT_GRACE`, 2 s, settable for tests) and calls
`ComponentControl::restart(Component::Bff)`; its outcome is a second action record (`restart_component`, target `private-ai-bff`),
because the call that asked has already been answered. Two saves within the grace give two restarts, which does no harm (`RestartUnit`
`replace` replaces a queued job, the new process reads the newest file).

- **systemd**: `restart` is `RestartUnit(unit, "replace")`, `try_restart` is `TryRestartUnit(unit, "replace")` on
  `org.freedesktop.systemd1.Manager` (https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html); both return
  once the job is queued. The manager is root, so polkit is not asked.
- **SCM**: `restart` is `ControlService(SERVICE_CONTROL_STOP)`, `QueryServiceStatus` polled until `SERVICE_STOPPED` within 30 s, then
  `StartServiceW`. A stop past the bound is recorded as a failure and the service is left alone (no kill). A service already stopped is
  only started; `try_restart` acts only on a `SERVICE_RUNNING` one.

**Why the answer reaches the browser.** The manager answers within milliseconds of the write and the restart comes 2 s later. The bff's
stop is graceful, but `with_graceful_shutdown` is documented only as "prepares a server to handle graceful shutdown"
(https://docs.rs/axum/latest/axum/serve/struct.Serve.html); whether it waits for a handler still waiting on the manager is not stated
(unverified), so the grace is what the design relies on.

**What fails.**

| Failure | Where it shows | State left | Way back |
| --- | --- | --- | --- |
| A refusal (the address rules, `Changed`) | 422 / 409 under the field | Nothing written, nothing restarted | Edit the value |
| The write fails (`Io`) | 502 / 503 | Old file (the rename is atomic), no restart | Retry |
| The address went away between the probe and the bind | The link does not answer | Linux: `Restart=on-failure` retries, then the start limit leaves the unit `failed`. Windows: the bff reports `Stopped` with the bind error | `pai node set web-listen <addr>` on the machine (the manager does not depend on the bff) |
| The restart fails (D-Bus or SCM error, stop past 30 s) or the manager dies within the grace | The link does not answer; on Windows after a slow stop the old address still does | New file, old process; `restart_component` failed in the journal | `systemctl restart private-ai-bff` / `Restart-Service private-ai-bff`, or the next boot |
| The new address is not reachable from this browser (a loopback address from a remote browser, a LAN IP the browser cannot route to) | The link does not answer from here | The bff runs where it was told | From a browser that can reach it, or `pai node set web-listen` on the machine |

**3. The bff: `PUT /api/settings/web.listen`.** The same route, guards and mappings as the other settings. When the manager answers `Ok`
and `value` differs from `expected`, the answer is **200 `{"url": "<url>"}`**; when they are equal, nothing moved: 204. The bff tells
the two apart with no reply field (the manager refuses `Changed` unless the line is `expected`, and writes nothing when `value` equals
it). The url is `moved_url(new, host)`, `host` the request's `Host` the guard accepted: a specific IP gives `http://<ip>:<port>/` (IPv6
in brackets); the wildcard gives the `Host`'s name or literal with the new port; a loopback address gives `http://127.0.0.1:<port>/`
(or `[::1]`) whatever the `Host`. The cookie is per host, not per port (RFC 6265 section 8.5,
https://www.rfc-editor.org/rfc/rfc6265#section-8.5), so it reaches the new port but names no session there: the sign-in page.

**4. The web UI's constraints** (the designer's brief holds the words). Before the save, a confirmation names the new url, warns when
the page's own host is not loopback and the new address is ("this browser will lose the web UI"), and when the address leaves loopback
for the LAN ("the sign-in will be on the network, over plain HTTP"; the user accepted plain HTTP on the LAN, 2026-11-17, so it informs
and does not refuse). After a 200 `{url}` the app enters a terminal "moved" state: every poll stops and the session-loss handling is
off, so the dying bff's 401s do not fall back to the sign-in page; one panel gives the link (same tab) and the
`pai node set web-listen <old value>` line as the way back. **No automatic navigation and no reachability poll**: the new origin could
only be probed with an opaque `no-cors` fetch, which a browser's private-network rules may block (unverified); a link the user follows
is what the user asked for (2026-12-04).

**5. Keys.** No new refusal key: `node-listen-invalid`, `node-port-in-engine-range`, `node-listen-unavailable`, `address-in-use`,
`gateway-port-in-use` and `node-setting-changed` cover `web.listen`; the texts of `gateway-port-in-use` and `bff-port-in-use` say the
component holds the port and nothing else on the machine may share it. `pai node set web-listen <value>` prints that the web service
restarts at `web_url(addr)`; an empty value prints the 23601 url.

**Trust.** The one new act is the manager restarting a fixed unit (`Component::Bff`, never a name from a caller), which it already may
as root or LocalSystem. A stolen session can move the web UI and cut the administrator off, which it could already do by changing the
instances; the way back needs a shell on the machine and `configure`. Fails closed: every refusal writes nothing and restarts nothing,
and a restart that fails leaves the old process serving. Moving the web UI on this node is an action with a real effect: the standing
deploy covers the packages, not a move, which needs the user's go-ahead.

### NS6 as designed on what NS4, NS5 and CM built (amended 2026-12-10)

Built: NS6a 831773c4, NS6b 1afdf478, NS6c 84e3c85c. The user's decisions of 2026-12-04 and 2026-12-10 ((a) to both, below) stand.

**What reads the folder: the manager, at each use** (`Manager::models_dir`, no cache): the picker's walk (`ModelFilesAs`, as root); a
download's staging and placement (the job keeps the folder it started in, and `discard_download` removes that folder's staging); the
cache adoption at a Start or Restart; the file delete's rule "only below the folder's four subfolders"; the origin read
(`model-origins.ini` rows keyed by the path relative to the folder); K1's projector check. **No running instance uses it**: since CM1
`run-instance` sets `LLAMA_CACHE` to `paths::instance_cache_dir()`, the render leaves `ModelsDir` out and model profiles name absolute
paths, so a change of the folder changes no argv, no render and no convergence digest. A symlinked folder works: `check_placed`
canonicalizes both the folder and the file. The manager's and the instances' units have no `ProtectHome=`, so a path under `/home` is
visible to both and the rights decide.

**1. What a save changes.** Nothing restarts and no instance is listed: 204 from the bff, as `node.engine-ports`. From the next call
on, the picker lists the new folder, a new download stages and lands there, the adoption scans it, and the file delete is bounded by
it. (The 2026-12-04 design's "the answer lists the running instances" predates CM1 and no longer holds.)

**2. The files already in the old folder: nothing moves, nothing is deleted** (the user's assumption, kept). The manager never copies,
moves or re-permissions a model: a move could be 49 GB across filesystems, would race the instances that map the files, and a root
move in folders others can write is the lever CM avoided. Accepted consequences, said on the page: a profile naming a file in the old
folder still loads (absolute paths, while `private-ai` can read them); that file leaves the picker's list; its Files list reports it
`outside`, so a delete with files keeps it; its origin no longer resolves (`origin: null`, the row kept and resolving again if the
folder is set back; a file in the new folder at the same relative path shows the old row until a download replaces it, accepted, rare);
a stopped download's partial is discarded from the folder its job started in. To move the models, the administrator moves the files
by hand and saves each profile's paths.

**3. The checks, in order, under `writing`; each refusal writes nothing.**

1. An empty value removes the line, and the default folder applies at the next use (`paths::default_models_dir`). It is not probed:
   removing the setting must always be possible as the way back.
2. `checks::node_models_dir`: `node-models-dir-refused` (empty, surrounding space, `;`, `#`, a control character, a relative path) or
   `node-models-dir-missing` (not an existing folder; a link is followed).
3. No download running: `node-models-dir-busy`. The check and the write hold the jobs lock, taken after `writing` (lock order:
   `writing`, then jobs), and `start_download` reads the folder inside its jobs lock, so a job either started before (refused) or reads
   the new folder.
4. **The access probe**, as `private-ai` with its groups: the hidden subcommand `pai-manager probe-models-dir <path>` started with CM's
   privilege drop and a cleared environment lists the folder, creates `.pai-probe-<16 hex>` with `O_CREAT|O_EXCL|O_NOFOLLOW` and
   removes it, bounded at 5 s and killed past that (a hung network mount), inside the bff's 15 s write bound. A failure or a timeout is
   `node-models-dir-no-access` (the folder, the account). Behind the `ModelsDirProbe` seam.
5. `expected` against the file's own line: `Changed`.
6. The one line written (`node_settings::apply`, `write_whole`, `POOL_MODE`), and the action record (`set_node_setting`,
   `node.models-dir`, never a refused path beyond its key's text).

The bff maps `node-models-dir-refused`, `-missing`, `-no-access` and `not-on-this-os` to 422 with `field` `node.models-dir`, and
`node-models-dir-busy` to 409; `pai node set models-dir <path>` (or `""`) uses the same verb.

**Links and home folders.** A link to a folder is stored as typed, not canonicalized (a stable name over a mount is the point; the code
that compares paths canonicalizes both sides). A path under a user's home is not refused by name: the probe decides. What a home adds is
an owner outside `pai` who can plant or swap files there; those reach an instance only when a profile names them, and a `pai` member
already names any path. Rejected: a deny list of trees (`/home`, `/etc`, `/var/lib/private-ai`), incomplete by nature, the probe already
refusing the trees `private-ai` cannot write.

**What this grants that did not exist.** A `pai` member chooses where `private-ai` writes downloads and where the manager's file
delete (as `private-ai`) may act, both bounded by `private-ai`'s own rights. A `pai` member already chooses every llama-server flag run
as that account, so no right is added beyond that account's. Root writes nothing in the folder; the probe child is `private-ai`.

**Windows** (decision 2, until NS6w-2 replaced it): `set_node_setting` answered `not-on-this-os` for `node.models-dir`, as CM's downloads, adoption and file delete
do: the probe cannot run as an instance's virtual account (each instance has its own, none can be logged on to from the manager), and
without it the LocalSystem walk would list files the instances cannot read. `GET /api/settings` still shows the value; a hand edit of
`manager.ini` sets it. The Windows save (user, 2026-12-11) is "NS6w" below.

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Manager to the probe child | The manager starts it, as `private-ai` (setgroups, setgid, setuid in `pre_exec`) | A child that is not `private-ai` would judge the wrong rights: the drop is the download job's code, and a drop that fails is a refusal | `node-models-dir-no-access`, nothing written |
| The folder's owner to the manager | Nothing (any folder `private-ai` can list and write) | Plant names the walk lists (root reads names, never contents); plant files a download is staged beside (the job writes as `private-ai`, links refused by `check_placed`) | the walk's bounds, `check_placed` |

Waiting until asked: moving the models with the folder, an origin keyed by absolute path, a reason in `NodeSettings` for a folder that
has gone missing since it was saved.

#### Decisions for the user (NS6, answered 2026-12-10: (a) to both)

1. **What the folder must allow `private-ai`.**
   - **(a) List and write, one probe, one refusal (chosen).** The folder is where downloads land (CM), so a folder the account cannot
     write breaks the page's Download later and far from the cause.
   - (b) List required, write only reported (`writable: false` in the answer): allows a read-only share of models, at the cost of a field
     on the verb, the bff and the page.
   - (c) Existence only, as designed on 2026-12-04: no child, but an unreadable folder shows its files in the picker (root's walk) and
     fails at the instance's load.
2. **Windows.** **(a) Refused, `not-on-this-os`, until CM's Windows path (chosen).** (b) Allowed with the existence check only: the
   LocalSystem walk then lists files the virtual accounts may not read.

### NS6w: the models folder saved on Windows (designed 2026-12-23; NS6w-1 built, green in CI 51236592484; NS6w-2 green in CI 51249419297 through the installed framework; NS6w-3 built, its page checked on Linux with the Windows row; no real Windows machine)

**What the manager does in the folder on Windows, read in the code.** It lists names and sizes, and deletes a profile's files by handle
(CM9w). It **writes nothing** there: the download job, the adoption and Strata's prepare answer `not-on-this-os`, and
`pai model-profile download` runs as the user who typed it. So a save changes one line of `manager.ini`, no SYSTEM write exists to
redirect, and "one account to probe as" is not needed: what every instance holds is the group `NT SERVICE\ALL SERVICES` (`S-1-5-80-0`,
"all service processes that are configured on the system" [1]), `llama.cpp_<id>` and `strata_<id>`, today's and later ones.

**What the save would newly allow, and why the delete changes first.** Today only an administrator picks the folder (users have no entry
on `config\`). Once a `pai` member can, the delete's rule "below the folder's four subfolders" is chosen by the caller: with the folder set to
a program's directory that everyone may read, a profile naming `<dir>\models\x` would make SYSTEM delete a file the member could not. On
Linux the delete runs as `private-ai` and the kernel refuses. A check of the folder at the save cannot replace that: a subfolder may have its own
DACL, and rights change later. So the bound is on each delete.

**Decisions**

1. **The delete takes only what the services may delete themselves.** On the handle CM9w already checked (opened with `READ_CONTROL` added),
   the object's own security descriptor must grant `DELETE` to the *services' identity* (3). No: `failed`, with a reason of its own, the file kept. The
   same for an emptied folder. No exception for the default folder: its files inherit modify for `S-1-5-80-0`. A file *moved* there from
   elsewhere on the same volume keeps its old DACL ("not when it is renamed or moved" [2]) and may now be kept; stated, not worked around. The parent's
   delete-child right is not counted (stricter than Windows). This holds for a hand-edited folder too.
2. **Which folders a save accepts**, in this order, each refusal writing nothing:

   | Check | How | Refusal |
   | --- | --- | --- |
   | A drive path, `X:\...`: no share, `\\?\`, `..` or second `:` | On the text, **before the path is touched**: a share would make SYSTEM sign in to a machine the caller names | `node-models-dir-not-local` |
   | A fixed drive | `GetDriveTypeW` answers `DRIVE_FIXED` [3]; mapped, removable and optical drives are out | the same |
   | An existing folder | opened once, `FILE_FLAG_OPEN_REPARSE_POINT` and `FILE_FLAG_BACKUP_SEMANTICS`; the next three use this handle | `node-models-dir-missing` |
   | The real path: no junction, link, mount folder or `subst` anywhere in it | not a reparse point, and `same_final` against its final path, a trailing separator aside; CM9w deletes nothing through a link, so such a folder would half work | `node-models-dir-link`, naming the real path to type |
   | A file system that keeps rights | `FILE_PERSISTENT_ACLS` ("the FAT file system does not" [4]) | `node-models-dir-not-local` |
   | The services can list and read it | (3), asking `0x1200a9`, the read and execute the MSI's SDDL uses | `node-models-dir-services-no-read`, with the command below |

   Before the table, NS6's text rule (surrounding space, `;`, `#`, a control character) answers `node-models-dir-refused`. A relative value answers
   `node-models-dir-not-local` on Windows, not NS6's `-refused`: that text already says to type a drive path. A real path that cannot be typed
   (unreadable, a share, a volume with no letter) is `not-local` too, never a `link` naming a path that would be refused again. The command writes
   a drive root as `"D:\."`: a backslash before the closing quote would escape it.

   No list of forbidden trees, as NS6 rejected it: a folder in a user's profile normally fails the last check, and one an administrator opened to the
   services is his choice. An empty value still removes the line unchecked, the way back. Busy, `expected` and the write are NS6's, the same code.
3. **The services' identity** is an Authz client context made of SIDs, no process and no logon: `AuthzInitializeContextFromSid` with
   `AUTHZ_SKIP_TOKEN_GROUPS` ("contains only the SID specified", which "can be an arbitrary" one [5]) for `S-1-5-80-0`, then `AuthzAddSidsToContext` [6] for the groups an
   instance's token also carries: Everyone, Authenticated Users, `SERVICE`, `BUILTIN\Users`. `AuthzAccessCheck` [7] on the object's owner, group and DACL, so
   deny entries count. Any failure is a no. A virtual account's token holds all five: read from a real service's in CI (51236592484). An entry naming one instance's own account is not seen.
4. **The manager sets no rights**, on the folder or on what it holds. `secure_folder` would replace the DACLs of the user's files, and a SYSTEM
   grant on a path a `pai` member names opens any folder to every service. The refusal gives an administrator the command
   (`*` before a numeric SID, permissions added to those there [8]): `icacls "D:\models" /grant "*S-1-5-80-0:(OI)(CI)RX"`, or `M` in place of
   `RX` if files are also to be deleted from PAI.
5. **Read is required, write is not** (a default; the user may overrule it). NS6 asks for write on Linux because downloads land there as
   `private-ai`; on Windows no service writes there. A read-only folder serves models, and a delete with files keeps them and says so. The day
   downloads come to Windows, their save check asks for write.
6. **Everything else is NS6's**: no instance restarts or notices (profiles name full paths), new instances are covered by the group, the old folder
   and its files are untouched, and its profiles keep loading.

| Option | Cost and risk | Verdict |
| --- | --- | --- |
| **A. Rights computed from the descriptor (Authz)** | One small Win32 module, used by the save and the delete. A computed answer, not a real open | **Chosen** |
| B. `GetEffectiveRightsFromAcl` | One call, but "may be altered or unavailable", leaves out authenticated users, and fails on an inherited deny entry [9] | Rejected |
| C. A probe service with its own virtual account | The real answer. A service to install, upgrade and remove, for a yes or no | Rejected here; it is the shape for Windows downloads, below |
| D. Keep the refusal | No work; an administrator edits `manager.ini`, and nothing is checked | The fallback if NS6w-1's CI is not green |

**A future SYSTEM write is ruled out, not solved.** When downloads come to Windows they run as a service with a virtual account of their own, never in the
manager: a planted junction then reaches only what that account may write. The handle check does not carry over to creating files.

**Trust boundaries**

| Boundary | Who is checked | What an attacker on the near side can do | Fails closed |
| --- | --- | --- | --- |
| A `pai` member to the manager (pipe or bff) | `configure`, as every node setting | Name any local folder the services can read: SYSTEM then lists its `.gguf` names and sizes, also in subfolders the services cannot open (names only, as root on Linux: accepted). Delete there only what the services could | the six checks, then 1 |
| The folder's writers (services, `pai`, whoever the administrator allowed) to the manager | Nobody | Swap the folder for a junction after the save: the listing may show another folder's `.gguf` names; a delete stops at the final path and at the services' right | CM9w, 1 |

**A symbolic link above the folder that leads to a share: accepted, no check added** (ruling, 2026-12-23). `FILE_FLAG_OPEN_REPARSE_POINT` covers the
last component only, so for `D:\a\link\models` with `link` -> `\\host\share` the open contacts `host` as SYSTEM before the final path refuses the folder. The
same holds wherever a stored path is used later: the listing (`walk_models_dir`), the stats before a delete (`linked_files`, `contained`) and the
delete's own open (CM9w). The save and the delete still refuse; a listing
through a link made later may show the share's `.gguf` names, as with a junction (the table above). What is left is the contact, and it gives nothing new:

- A `pai` member needs no link for it. No check refuses a share in a model profile's `model`, so `ModelInfo` and `LinkedFiles` already open `\\host\share\x.gguf` as SYSTEM,
  and an instance opens it to load it. On the network the two accounts are one: LocalSystem "presents the computer's credentials to remote servers" [10], and a
  virtual account uses "the credentials of the computer account" [11].
- Anyone else needs the right to create symbolic links, Administrators' by default [12], or Developer Mode [13], and write access above the folder. A junction, which needs neither,
  may not name a network volume [14].

| Option | What it closes | Verdict |
| --- | --- | --- |
| **Accept** | Nothing; stated here | **Chosen** |
| Look at each prefix from the drive root down before the open | A link already there at the save. Not a swap during it, not a link made after it, which every listing follows, not a profile's own path | Rejected: code and a seam method for the one case that matters least |
| Refuse shares in every path, open each component relative to its parent's handle | All of it | Rejected: it takes away models on a share, which work today (inferred, not run), and is a path resolver of our own |

Row 1 of the table stays: it is a test on the text, and a share is no models folder here. **Reopen when** the manager's network identity becomes worth more than an instance's.

**Not checked, said in the docs**: files inside with rights of their own (the load then fails with the engine's message), free space, a folder
that changes after the save.

**Slices**

- **NS6w-1, the bound on the delete.** `windows/service_rights.rs` (new: the context and the check), `Handles::services_may_delete`,
  `HandleRemover`, one text. No page change, and good alone. Linux: with the scripted seam an object the services may not delete is never marked, is
  reported `failed` with the new reason, the others go, the folder walk stops at one. Glue: check and clippy for the Windows target. **CI only**: on NTFS a file
  granting the services modify goes; one granting `RX`, one with a deny entry and one with no entry stay; the tests of `remove_by_handle` grant `S-1-5-80-0` on their
  temporary root first, or they turn red; a throwaway service under a virtual account writes the groups of its own token, which must hold the five SIDs (they do); the CM9w step still passes in the default folder.
- **NS6w-2, the save in the manager.** One `set_models_dir` for both systems; `ModelsDirProbe` answers `Result<(), Refusal>`; the text rule and the verdict on the facts read from the
  handle are pure functions; the glue in `windows/models_folder.rs`; the three texts in `cli.toml`. `pai node set models-dir` works with it. Linux: every row
  of the table and their order, a share refused with the disk never asked, the blank value unchecked, `Changed`, Linux's own tests unchanged. **CI only**: as a fresh `pai`
  member, a plain folder with the grant is saved and listed; the same folder without the grant, a junction to it, a folder below a junction, and `\\localhost\c$\...` are
  refused with their keys and `manager.ini` keeps its bytes; the folder's DACL is the same before and after; a profile's file there is deleted; the blank value restores the default. Starts only after NS6w-1 is green in CI.
- **NS6w-3, the page.** After a designer's brief: the bff stops sending `readOnly`, the page's read-only branch and `settings-models-dir-by-hand` go, the three refusals get
  their text, the invalid-path example is a Windows one there, the note says downloads from the page do not exist on Windows. All of it testable on Linux; CI adds one `PUT /api/settings/node.models-dir`. Then the docs that say Windows refuses.

**Unchecked after all three**: a real Windows machine, ReFS, a folder with a million files, a real model loading from the chosen folder.

Sources: [1] https://learn.microsoft.com/en-us/windows-server/identity/ad-ds/manage/understand-security-identifiers;
[2] https://learn.microsoft.com/en-us/windows/win32/fileio/file-security-and-access-rights;
[3] https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdrivetypew;
[4] https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getvolumeinformationbyhandlew;
[5] https://learn.microsoft.com/en-us/windows/win32/api/authz/nf-authz-authzinitializecontextfromsid;
[6] https://learn.microsoft.com/en-us/windows/win32/api/authz/nf-authz-authzaddsidstocontext;
[7] https://learn.microsoft.com/en-us/windows/win32/api/authz/nf-authz-authzaccesscheck;
[8] https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/icacls;
[9] https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-geteffectiverightsfromaclw;
[10] https://learn.microsoft.com/en-us/windows/win32/services/localsystem-account;
[11] https://learn.microsoft.com/en-us/windows-server/identity/ad-ds/manage/understand-service-accounts;
[12] https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-10/security/threat-protection/security-policy-settings/create-symbolic-links;
[13] https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createsymboliclinkw;
[14] https://learn.microsoft.com/en-us/windows/win32/fileio/hard-links-and-junctions. The final path and the open flags: CM9w's sources.

### What `pai` gets

- `pai node show`: the four settings (value, effective, reason) and the gateway's installed, enabled, state.
- `pai node set web-listen|gateway-listen|engine-ports|models-dir <value>` (an empty string removes the line, `web-listen` writes the
  install's address), through `SetNodeSetting`, refusals as `cli.toml` texts; `web-listen` prints that the web service restarts and the
  new url.
- `pai gateway on|off`, through `SetGatewayEnabled`. `pai key` stays as it is.

The CLI is also the recovery path of a web UI moved where its administrator cannot reach it.

### Trust boundaries

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Browser to bff (`PUT /api/settings/...`) | The session cookie, `Host` and `Origin` guards | With a stolen session: move the web UI (to the wildcard, onto the LAN in clear), turn the gateway on, point the models folder at any existing folder the instance account can list and write | 401 / 403 |
| bff to manager (`...As`) | The bff's uid / SID, the principal's `pai` membership at each call | A compromised bff: the same as a `pai` member, as for every `As` verb; no unit name, file or key outside the closed list | `NotAuthorized`, session ended |
| `pai` to manager | polkit `configure` / the `pai` token | A `pai` member: the same | refused, recorded |
| Manager to systemd / SCM | root / LocalSystem | Fixed unit names only | the call's error, the file already written (reported, not rolled back) |

**What this grants that did not exist.** Before this step `bff.ini`, `gateway.ini` and `manager.ini` were edited by root or an
Administrators member only. A `pai` member can now expose the web UI and the gateway on the LAN (plain HTTP, as accepted for the web UI,
2026-11-17) and choose the models folder (bounded as NS6 says). `[Hf] ClientId`, `[Bff] Hosts`, `gateway-keys.ini` and `hf.ini` are
outside the list: a setting joins it only by a design change (the gateway keys joined through their own verbs, below).

### Files on disk

- **Linux**: `0644 root:root` for all three; the manager writes them by temp plus `rename` in `/etc/private-ai/` (its
  `ConfigurationDirectory=`). `gateway.ini` is a conffile: once the manager edits it, a package upgrade that changes the shipped file
  meets dpkg's conffile prompt, as after any administrator's edit (accepted, said in the docs).
- **Windows**: `bff.ini` keeps its own DACL: the manager swaps the temp file in with `ReplaceFileW`, which keeps the replaced file's
  DACLs ([ReplaceFileW remarks](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew)); a missing `bff.ini`
  is created with the MSI's SDDL set explicitly, never by inheritance. `MoveFileExW`'s page says nothing on whose DACL survives a
  same-volume replace, so it is not relied on. `manager.ini` inherits `config\`'s DACL (services read, users none). `gateway.ini` waits
  for GW8.
- A new models folder's rights are the administrator's; the manager does not set them (a root `chown` on a path a `pai` member names is
  a lever onto any folder); NS6 probes them as `private-ai` before the save.

Built: NS1 (`pai-core` checks and `node_settings`) 42d9be94, NS2 (`NodeSettings`) 8fc46d71, NS3 and NS3b (the Settings shell, read
only) f49e60c0 and 093489d0, NS4a to NS4c (`SetNodeSetting(As)` for `gateway.listen` and `node.engine-ports`, the Network saves, `pai
node show|set`) dc2c1936 to 3ab1be11, NS5 and NS6 above, NS7a to NS7c (the gateway switch) f9b5404c and 9982f41f.

Waiting until asked: `[Bff] Hosts` and `[Hf] ClientId` on these pages, an automatic rollback, the gateway's Windows service (GW8), a
director's node settings (step 14: the director forwards these verbs unchanged to the node, whose file wins: Part 2, decision 9).

### Decisions for the user (answered 2026-12-04: (a) to both)

1. **A move that leaves the web UI unreachable.** (a) **The probe before the write, no automatic rollback; the way back is `pai node set
   web-listen` on the machine (chosen)**: smallest, catches a wrong IP and a busy port. (b) Plus a revert by the manager when the new
   bff is not accepting on its address 15 s after the restart: catches a bind that fails late; one more thread and state in the manager.
   (c) A move confirmed from the new address: the manager reverts unless the new web UI is opened and confirmed within 60 s (as a display
   resolution dialog): also catches an address the browser cannot reach; a new verb and a timer across a restart.
2. **Who may change these settings.** (a) **`pai` members, as every other write (chosen)**. (b) `pai` members, but `web.listen` and the
   gateway's switch need the password typed again at the save: more friction for the two changes that open a port to the LAN.
3. **Decided (user, 2026-12-10, NS5): a move to a loopback address asked from a remote browser: (a), warn and allow.** Closing the web
   UI to the LAN is a legitimate security act, and the way back is the one decision 1 accepted. Rejected (b): the bff refusing a loopback
   target when the request's peer is not loopback, which makes this remote lock-out impossible but means closing the LAN needs a shell on
   the machine. A LAN IP the browser cannot route to stays possible under both.

### Gateway keys from Settings > Gateway (brief 58 section 7 item 3, user 2026-12-10): built (GK1 c79281ad, GK2a ea57f78a, GK2b and GK3 1f5bc90d, GK2c bc1669d6, GK2d 02b6daf2)

The Gateway page lists the gateway's API keys, creates one (its text shown once) and deletes one, beside `pai key create|list|delete`.
The page never reads or writes `gateway-keys.ini`; it calls the manager's key verbs, which keep the file. This lifted step 13f's "keys
file stays out: secrets" for the keys alone.

**What it stands on** (built with the gateway, GW2b 374a61c8, protocol 5): the record `gateway-keys.ini` in
`paths::system_config_dir()` (`/etc/private-ai/`, 0600 root; Windows `SECRET_FILE_SDDL`), hashes only (`[<id>]` `Name`, `Sha256`,
`Created`, `CreatedBy`, at most 64: `pai_core::api_keys`), written under `writing` by temp plus rename. The key is
`pai_<id>_<64 hex>`, 32 bytes of the OS source; nothing keeps its text. `CreateApiKey(As)`, `ListApiKeys(As)`, `DeleteApiKey(As)` on
both transports, guarded by `configure`; the `As` form passes `check_principal`; `CreatedBy` is the principal of an `As` call; a create
reply that is no key is refused with a fixed text, never the body. Every call writes an action line, done or refused, naming the key's
id only, never its text. The gateway pulls the hashes in `GatewayConfig` every 5 s, so a deleted key is refused within 5 s. Refusal
keys: `api-key-name-invalid`, `api-keys-full [64]`, `api-key-unknown`, `api-key-record-invalid [field]`, `api-key-no-random`,
`api-key-no-account`. So the web side needed no manager change and no protocol step.

#### Decisions

1. **Who writes the keys file: the manager, as the signed-in `pai` member through the `As` verbs.** Rejected: the bff writes the file
   (the one service facing the network would hold a root file's write right and the record of a secret; rejected as for `bff.ini`, NS
   option C); `pai key` only (the user asked for the page).
2. **The text is shown once and never again.** By construction: the record holds a SHA-256 only (the reason, NIST SP 800-63B-4, is in
   "Authentication: API keys"). The create's 201 is the only place the text exists after the manager's answer. A lost answer (a 504, a
   closed tab) leaves a key listed whose text nobody has: the page re-lists after every create, error or not, and the administrator
   deletes that row. The bff never retries a create (a retry would make a second key).
3. **The text crossing the bff to the browser on plain HTTP** (user, 2026-12-10: (a)). On a LAN address the 201 body crosses the
   network in clear, as the sign-in password and the session cookie already do (accepted, 2026-11-17).

   | Option | Protects against | Cost |
   | --- | --- | --- |
   | **(a) Allow, and say so at the create when the page is not on a loopback host (chosen)** | Nothing new; an honest note | One line of text, the page reading `location.hostname` |
   | (b) Refuse the create (409, a new key) when the request's peer (`ConnectInfo`) is not loopback | A passive reader of one create | Nothing real: that reader also has the administrator's cookie and password from the same link, signs in and makes a key of their own. Keys then need a shell or an SSH tunnel on a LAN install |
   | (c) Ask the password again at the create | A stolen idle session | The password crosses again in clear; more friction |

   The cure for (b)'s threat is TLS for the web UI, waiting until asked. Whatever the option: the 201 and the list carry
   `Cache-Control: no-store`; the bff writes no key text to its log (the client's `Key` redacts in `Debug` and `Display`); the page keeps
   the text in component state only (no `localStorage`, no URL), drops it when the dialog closes, and offers Copy.
4. **What the list shows: id, name, created (UTC), created by** (user, 2026-12-10: (a)). Never the text, never the hash. **Last used:
   not now.** Only the gateway sees a key used (its request log, in the journal the bff's account cannot read). Options: (a) none now;
   (b) the gateway reports each key's last use to the manager (a verb answered to the gateway's account alone, PROTOCOL step) and the
   list gains `lastUsed`: a write path from the gateway into the manager and a timing signal per key; (c) the bff reads the journal:
   refused, it has no right and should get none. (b) is the path when asked, additive.
5. **Revoke: `DELETE`, by id, any key, by any `pai` member**, as `configure` everywhere: an administrator may delete a key another made.
   Effective within 5 s; requests already admitted run on. The page confirms, naming the key's name and id.
6. **Audit: the manager's action record, unchanged**: `caller` (the bff's account), `principal` (the signed-in user), the key's id.
7. **Windows.** The verbs and the record work, but no gateway reads them until GW8. The routes are the same on every OS; the page shows
   the keys card only while `GET /api/gateway/enabled` answers `installed: true`, so Windows and a Linux node without the `-gateway`
   package show none (their keys stay reachable through `pai key`).

#### The routes (all behind a session, the `Host`, `Origin` and `Sec-Fetch-Site` guards as every write; each a `current` use that moves the idle deadline)

| Route | In | Answer |
| --- | --- | --- |
| `GET /api/gateway/keys` | | 200 `{"keys": [{"id", "name", "created" (unix seconds), "createdBy"}]}` in the record's order, through `ListApiKeysAs` on the read's bound |
| `POST /api/gateway/keys` | `{"name": <text>}` | 201 `{"id", "key"}` through `CreateApiKeyAs` on the write's 15 s; the page re-lists for the row |
| `DELETE /api/gateway/keys/{id}` | | 204 through `DeleteApiKeyAs` on the write's 15 s |

Refusals, in the bff's shape `{key, args}` (and `field` where a field is at fault): 401 `session-required` first, the manager not asked;
400 `gateway-key-malformed` for a body that is not that object with one string, the manager not asked; 422 `api-key-name-invalid` with
`field` `name`; 409 `api-keys-full [64]`; 404 `api-key-unknown` on a delete (also for an `{id}` that is not 8 lowercase hex, which the
bff refuses without asking); 502 `api-key-record-invalid [field]` (every route fails until root repairs the file); 503
`api-key-no-random`; 403 `session-not-administrator` ending the session; 503 `client-unavailable`, 504 `client-timeout`, 502
`client-other` as every write. `api-key-no-account` cannot reach the bff (an `As` call always names its creator) and falls to 502
`client-other`.

#### Trust boundaries

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Browser to bff | Session cookie; `Host`, `Origin`/`Sec-Fetch-Site` guards (CSRF) | With a stolen session: make keys (up to 64) and delete every key, which stops every gateway client; read names and creators | 401; 403 ends the session |
| LAN between browser and bff | Nothing (plain HTTP, accepted) | A passive reader sees the key text of a create, as it sees the password and cookie | Decision 3 |
| bff to manager (`...As`) | The bff's uid / SID; the principal's `pai` membership at each call | A compromised bff: what a `pai` member can, as for every `As` verb; never a hash or another key's text (no verb answers one) | `NotAuthorized`, nothing written |
| Gateway to manager (`GatewayConfig`) | The gateway's account alone | Unchanged | Unchanged |

What this grants that did not exist: a `pai` member could already make and delete keys with `pai key` (polkit `configure`); the page gives
the same right through the web UI and so across the LAN. No new account, right or file.

Waiting until asked: last used (decision 4 (b)), a key's rename, expiry, per-key models, TLS for the web UI.

## Revisions that do not go stale on their own (defect 19d, `PLAN.md` step 19): built (B1 88e4d387, B2 16c0230d, F1 63ab8839, 2026-12-04)

Three revisions guard the web saves:

- the server file and a server profile: `server::revision`, SipHash-2-4 of the whole text under a 16-byte key drawn at each bff start,
  keyed so a revision is no offline oracle on `OpencodeApiKey`, which the text holds ("Saving the server file from the web", option A;
  the user accepted one 409 and a Reload after a bff restart);
- a model profile: `model_profiles.rs` `section_revision`, an unkeyed SHA-256 of `<file> LF <section text>`, lowercase hex ((a) below);
- an instance profile entry: `instance_pool.rs` `revision`, an unkeyed SHA-256 of that entry's own bytes ((c) below).

The defect (found by red tests): a model save mapped the manager's `Changed` to 409 though the page's own section was untouched (another
section saved between the bff's read and its write); saving one instance profile entry made its siblings' pages 409; after a 409 a page
could only drop its edits; and a keyed model revision did not survive a bff restart. A restart alone does not make a page 409:
sessions are in memory, so the next save after a restart is 401 and the page gives way to the sign-in.

**(a) The model profile revision.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. Unkeyed SHA-256 of the same input, `<file> LF <section text>`, lowercase hex** (as the entry's revision) | One function changed | A revision is a public function of the section's text. Every holder of one is a signed-in `pai` member who can read the whole file through the manager anyway; `models.ini` holds no withheld value (the Hugging Face token is the manager's account record, not a key of the pool). A hand-written secret key in a section would be guessable offline only from a leaked revision AND every other byte of the section, and only if it is short | **Chosen** |
| B. Keep the key, persist it (Linux `StateDirectory=private-ai-bff` 0700, a 0600 file; Windows an MSI folder writable by `NT SERVICE\private-ai-bff` only) | New writable state for a service that has none (`ProtectSystem=strict`), packaging on two OSes, backups carry the key, a rotation story | None for the oracle; more to build and to get wrong than the leak it closes | Rejected for the model pool; the way to go for the server file if ever needed |
| C. The manager hashes (a verb answering a keyed revision with its own persistent key) | A new verb across D-Bus and the pipe and manager state | Same as B, one hop further | Rejected |

The server file and the server profiles keep their per-start keyed revision: they hold `OpencodeApiKey`, and a restart already ends the
session that could have saved them. When a page is made to outlive its session (the designer's call), B is the change for them.

**(b) One retry on `Changed`, in the bff.** On the manager's `Changed`, the save reads the file again ONCE and recomputes the revision of
its own section (model profile) or entry (instance profile) on the fresh text: if it still equals the body's revision, it applies the
body's edits to the fresh text and runs the same checks and the same `WriteFileIfAs` / `SetInstanceProfileModelAs` once more; if not, 409
(a real conflict). A second `Changed` is 409. Safe because `Changed` means nothing was written (the compare is the first thing under the
manager's `writing` lock), so the retry is a fresh write, not a replay. A limit that runs out before the retry's write is sent answers 503,
after it is sent 504; a save whose answer is already given sends no retry. Rejected: a section-scoped compare-and-swap in the manager (a
new verb in four files for a window of milliseconds the retry covers). The server file's save gets no retry: its revision is the whole
file, so a `Changed` there is always a real conflict.

**(c) A revision per instance profile entry**: the SHA-256 of that entry's own bytes only (the profile id, the model id and the entry's
keys in the file's order), so a sibling entry's save, a server profile switch and an added entry leave it alone. The entry PUT answers the
revision of the text read back after the write. The profile page keeps its whole-profile revision, which none of its writes carries.

**(d) What the page gets to rebase.** Nothing new on the wire: a 409 stays `{key, args}`. The page that keeps its edits reads the
profile again, takes the fresh `revision` and values as its base and keeps the user's edits on top; a key edited on both sides is the
designer's to show. Rejected: the fresh document inside the 409 (a second document builder on the write path, for one round trip saved).

**Trust boundaries.** Unchanged: browser to bff (session cookie, same-origin guard), bff to manager as the signed-in user (`As` methods).
The retry is the same principal's same write, judged again by every manager check; it can only land what the body asked on a section
the page read unchanged. A revision reveals a hash of text the same session already reads. Fails closed: a re-read that fails, a changed
own section, a second `Changed`, each a 409 or the read's own error, nothing written.

## Unattended clients: the group `pai-automation` and the right `tune` (user, 2026-12-06): built (AU1 f9cd3213, AU2 3446f06e, AU3 09ff417e, AU4 677c8d7b, AU5 aacf82ff; 2026-12-11 and 12)

The user's choices (2026-12-06, `PLAN.md` step 20): their own account `emiliano` joins `pai-automation`; `tune` covers creating, copying
and deleting model profiles and adding or removing a model in an instance profile; no lease.

**The problem** (user, 2026-12-06). An agent or a CI job on the node runs `pai` from a session that is not the active local one (an SSH
session, `loginctl` `Remote=yes`, as a member of `pai`) and every verb answered `NotAuthorized`: `control` is `yes` only in an active
local session and `auth_admin` otherwise (polkit applies `allow_active` to "clients in active sessions on local consoles" and `allow_any`
to every other client, polkit(8) "Declaring Actions"), and `configure` is `auth_self_keep` for `pai`, a password no agent can type. The
user chose a framework feature over a hand-made polkit rule or account. The go-ahead per run that `AGENTS.md` asks for stays a rule of
the agents, enforced by their harness; this design gives the node an identity that can act without a password, not a way around the
go-ahead.

polkit's `subject.isInGroup` reads the user's groups with `getgrouplist(3)` at each check (`push_subject`,
`src/polkitbackend/polkitbackendduktapeauthority.c` in polkit-org/polkit), so a membership change counts at the next call, as the
manager's own `is_member` does. On Windows the pipe admits interactive users, Administrators, SYSTEM and the bff's service SID and denies
network logons (`PIPE_SDDL`).

### Options for the identity

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. A group `pai-automation`, shipped empty; its members get `control` and a new narrow right `tune` with no password, from any session** | One group (sysusers, the MSI), one polkit action, rules lines, one `Action` variant, the Windows `allowed` arms and one pipe ACE | Every process of a member account acts without a prompt: it can restart instances and rewrite model profiles. Bounded by `tune` (below), revoked by removing the member, recorded with the account | **Chosen** |
| B. Option A with a dedicated account (`pai-agent`) as the only member | A's cost, plus an account the administrator makes and a way for the agents to run as it (`ssh pai-agent@localhost` with a key, or a sudoers line), and its own `settings.ini` and bench database | Only that account's processes get the rights; the key or sudoers line is itself a standing credential | A's code serves both; the user chose A on their own account (2026-12-06) |
| C. A bearer token the manager issues (`pai automation token create`), sent with each call | A new method family over every verb, a hashed record, expiry, rotation | A third way to carry authority beside the transport's identity and the bff's principal; the token sits in a file the same account reads, so it adds nothing over A but expiry | Rejected now |
| D. The bff's HTTP API with a token | bff routes for every verb the bench uses; `pai bench run` talks to the manager, not the bff | The token crosses plain HTTP; the bff would hold a right of its own for the first time | Rejected |
| E. Loosen the shipped defaults (`control` `yes` for `pai` in any session, `configure` without a password for `pai`) | Two lines | Every member, everywhere, loses the prompt for every write, server profiles and boot included | Rejected |

### The right: `tune`, not `configure`

`configure` lets a caller write a server profile (address, port, `Devices`, the instance's API key read unwithheld), create and remove
instances, switch boot, rewrite the components' settings, the HF account and the gateway keys. A sweep or a preset tuning needs none of
that. So a third action, `org.privateai.manager.tune` (`Action::Tune`, defaults `no`/`no`/`no` like `configure`), gates exactly these
verbs on every transport:

- `write_file` and `write_file_if` of `models.ini`; every other file stays `configure`;
- `create_model_profile` and `create_model_profile_named` (a copy is a create);
- `delete_model_profile` (the section only); its refusal while an instance profile lists the model (`model-profile-assigned`) holds;
- `set_instance_profile_model`, `add_instance_profile_model` and `remove_instance_profile_model`;
- the reads `instance_profiles` and `instance_profile`.

Everything else stays `configure`: server profiles, boot, creating and removing instances, an instance's address and its instance
profile switch, creating, copying and deleting instance profiles, every name and tag (labels an administrator reads), the HF account, the
gateway keys and the components' settings. `ReadFile` keeps asking `configure` quietly for the API key, so a `tune` caller sees
`OpencodeApiKey` withheld. The `As` path is unchanged: a principal needs a current `pai` member and no right of the bff's.

Who gets `tune`: a member of `pai-automation` (`YES`, checked first, so a member of both groups gets no prompt), a member of `pai`
(`AUTH_SELF_KEEP`: a desktop member's model profile write prompts as before, for `tune` instead of `configure`), nobody else (`NO`).
`control`: a member of `pai-automation` `YES`, everyone else the shipped defaults.

**Files on disk.** `tune` deletes no file. Under the manager `pai model-profile delete --delete-files` deletes nothing in the client
(CM9, `PLAN.md` step 26): it sends the roles it picked to `DeleteModelProfileWithFiles`, the web's verb, which asks `configure`, judges
the shared files itself and removes the section and the files together in its child running as the instance account, pruning the folders
it emptied ("An instance serves only its own model profiles" (8)); `run_model_profile_delete` in `crates/cli/src/cli.rs`. That is Linux:
on Windows the verb answers `not-on-this-os` (rule 13 there), so `delete --delete-files` refuses and removes neither the section nor a
file, while a delete without files works as before. On Linux a member of
`pai-automation` alone cannot delete a model file, and a `pai` member can, with the `configure` prompt. No verb deletes a file for `tune`:
that would be a delete of a path a caller names, for a want no step has. Direct (macOS) keeps the client's delete as the user. An agent
that must never delete model files needs an account outside `pai` (option B).

**The risk `tune` keeps** (weighed for the widened scope, 2026-12-06). A model profile is llama-server's argv: a `tune` caller can point
`model` at any file the instance account reads, set any key the router accepts, and use every GPU; the device keys stay bounded by
`model-profile-device-outside` and every content check runs. The widening adds: **what an instance serves** (a model added to or removed
from an instance profile; address, port and API key stay out of reach; taking every model out is denial of service, which `control`
already allows); **downloads** (a created profile's files fetched into the node's folder with the node's Hugging Face token: disk fill and
egress, the token never read); **loss of configuration** (a delete or remove keeps no copy; the record names the account, verb and id,
not the text). Mitigation, a preference: the tuning agent copies a profile and tunes the copy, deleting only what it created; the manager
does not enforce it. It still cannot bind the instance to a new address, read the API key, create or remove an instance, switch boot,
delete a file, or touch another component.

### What each side can do, and what fails closed

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Member process to the manager (bus) | The bus's uid, polkit reading the uid's groups now | `control`, `tune` as above | Group missing or lookup failed: `isInGroup` false, the shipped defaults (`no` for `tune`) |
| Member process to the manager (pipe) | The token's groups, read at logon | The same | The group's SID not found at the manager's start: no ACE, the pipe refuses the token |
| Non-member, any session | as before | nothing new | as before |

Off by default: the group ships empty. Enabled by the OS administrator, as `pai` is: `sudo usermod -aG pai-automation <user>` (Linux,
counts at the next call), `Add-LocalGroupMember -Group pai-automation -Member <user>` (Windows, at the user's next logon). No `pai`
command or web route adds a member: that would give the manager a verb that edits the OS group database, a root verb the step 14 manager
would have to hand to its helper. Revoked by removing the member; a site caching NSS delays it by the cache's lifetime. Later, not now:
the node page listing the members (a read).

**Audit.** Every `record_action` line carries `account=<name>` (Rust `{:?}` quoting, `-` when it does not resolve), from
`Authority::account_name`: `journalctl -u private-ai-manager | grep 'account="<member>"'`.

**Windows** (type-checked, the group checked in CI). The framework's MSI creates the local group `pai-automation` empty and never removes
it; `TokenFacts.automation_member`; `allowed` gives `Control` to it and `Tune` to `pai_member || automation_member || SYSTEM`. The pipe's
DACL gains `(A;;0x12008b;;;<SID of pai-automation>)`, the SID looked up when the manager builds the pipe (not in an MSI SDDL); the `NU`
deny stays first. A scheduled task or a service-hosted CI runner logs on as batch or service, not interactive, which is why the ACE is
needed. Unverified: whether a Windows OpenSSH session's token carries `NETWORK` (S-1-5-2), which the deny ACE would refuse; to check in a
CI run before Windows is called done for SSH.

**Step 14.** Nothing moves to the helper: `tune` is checked like `control` and `configure`. The manager without root needs the
`org.freedesktop.policykit.owner` annotation on `tune` as on the other two. Across nodes the group is a node-local identity.

**`pai bench run --db`** (AU5): overrides `BenchDb` for one run, writing nothing to `settings.ini`, since `BenchDb` points at the public
`benchmarks/bench.db` on this machine.

**No lease** (user, 2026-12-06). A lease (`pai automation allow --for <hours>`, `[Automation] Until` in `manager.ini`) would make the
go-ahead expire on its own, at the cost of the user acting before each run. Not built; additive to A if wanted later.

## Headless `configure` and `tune` for `pai` (accepted 2026-12-13, prioritized 2026-12-21)

This amends "Who is an administrator" and the Linux grants in "Unattended clients": only the
password challenge for `pai` on `configure` and `tune` is removed. The earlier rejection of
option E still applies to its separate proposal to widen `control`.

**Before this change.** The previously installed `/usr/share/polkit-1/rules.d/50-private-ai.rules` matched
`polkit_rules()` in `xtask/src/linux/system_files.rs`: `pai-automation` gets `YES` on `control`
and `tune` first, then `pai` gets `AUTH_SELF_KEEP` on `configure` and `tune`, with `NO` for
other subjects on those two actions. The reported SSH session was `Remote=yes`, `Type=tty`,
`Active=yes`, with the user in `pai`; the non-interactive `pkcheck` returned exit 2 on
`configure`, and `StartDownload` was refused without an agent. `Active=yes` is not proof of
a local seat or an agent. `Manager::begin_download` asks `configure` before validating the
request or registering a job (`crates/manager/src/manager/download.rs`). The manager checks
the system-bus sender, not a username from the request, and only an affirmative polkit
answer passes (`PolkitAuthority::check`, `crates/manager/src/manager/dbus.rs`).

**Decision.** Replace the callbacks in the existing core package's rule, not with a second
file. Use one decision per exact action, with the reserved `private-ai` service account's
denial ahead of either group grant for the three manager actions. Match the OS-resolved
`subject.user` (`private-ai`, the account declared in `sysusers()`), not a process name, UID
literal, session property, or the absence of an interactive shell. This node's group
database lists `private-ai` in `pai`; the design does not rely on an administrator removing
that membership or on the service account never being added to `pai-automation`.

| Linux polkit subject | `configure` | `tune` | `control` |
| --- | --- | --- | --- |
| `private-ai`, even in either or both groups | `NO` | `NO` | `NO` |
| `pai` only | `YES` | `YES` | Not handled |
| `pai-automation` only | `NO` | `YES` | `YES` |
| In both groups | `YES` | `YES` | `YES` |
| Neither (including `sudo`, `wheel` or `adm` alone) | `NO` | `NO` | Not handled |

Other action IDs are not handled, including for `private-ai`. Neither `local` nor `active`
enters these decisions. Keep the `.policy` defaults unchanged: `configure` and `tune` fail
closed if no rule handles them, while `control` keeps its default path for all callers
except the explicit service-account denial and the existing automation grant. `control`
for a `pai`-only caller can therefore still require authentication over SSH; this decision
does not promise that every CLI verb is prompt-free. Do not change the D-Bus policy, action
IDs, manager verb gates, group provisioning, Windows, or macOS.

The package replaces the existing file at upgrade; no data migration or new credential.
[polkit(8), "Authorization Rules"](https://polkit.pages.freedesktop.org/polkit/polkit.8.html)
documents the reload and first definitive answer, in basename order with `/etc` first on
a tie. One callback avoids a shipped grant preceding the service denial and avoids an
automation grant depending on another callback's fall-through. Site rules can still
decide first: if the installed result differs, inspect administrator-managed and vendor
rules in that order of evaluation, not by adding another framework override.

**Alternatives and risk.** Keeping `AUTH_SELF_KEEP` and using a text agent preserves the
password check but adds an interactive prerequisite to SSH and does not satisfy unattended
calls. A per-host override adds upgrade drift and precedence checks on each node.
Changing only the shipped rule gives one package-level regression matrix and no new
runtime dependency. The trade-off accepted on 2026-12-13 is that any process of a `pai`
administrator, including one running with a compromised login, can use both rights
without confirming the account password again. This also applies to quiet `configure`
checks, such as unwithholding the instance API key after the separate `control` read gate
has passed. `pai-automation` alone still cannot configure. The web boundary is unchanged:
only the authenticated bff service identity can call `Authenticate` (PAM/password and
`pai` membership for sign-in); guarded `As` calls still require that sender and a current
`pai` principal, with no polkit fallback (`authenticate`, `authorize_as` and
`check_principal` in `crates/manager/src/manager/service.rs`).

**Checks:** The generated rule matrix passes. Installed on this node from 74c24808 on 2026-12-21; an active
SSH TTY of a `pai` member without an agent gets `pkcheck` exit 0 on both actions and `StartDownload` reaches
validation. The `pai`-only and non-member probes remain unrun (`PLAN.md`).

1. Test first in `xtask`: evaluate the generated JS with the existing rules harness.
   Give the stub a distinct `subject.user` independent of its group list. Pin the table
   for a local active session, a remote active session and an inactive/no-seat subject.
   In particular, give `private-ai` both groups and expect all three denials, and give
   the automation-only subject no `configure`. Unrelated actions must be unhandled and
   all three `.policy` defaults for each of `configure` and `tune` must remain `no`.
   Keep the existing manager/BFF authentication and principal regression checks.
2. After an authorized package install on a disposable Linux node, use a fresh SSH login
   with no desktop or text agent, no cached authorization, and no `sudo` for the probes.
   Use a `pai`-only account so automation cannot mask a broken `tune` grant. Check
   `configure` and `tune` with [pkcheck(1)](https://polkit.pages.freedesktop.org/polkit/pkcheck.1.html)
   against that login's subject (use `--system-bus-name` for a live connection or the
   `--process` PID/start-time/UID form); omit both interaction and internal-agent flags.
   Expect exit 0 for each, not exit 2; a non-member should get exit 1 for both and an
   automation-only account should get exit 1 for `configure`. A process actually
   running as `private-ai` should get exit 1 on all three manager actions. Then exercise a guarded
   `tune` read (`InstanceProfiles`) and a `StartDownload` request with an invalid profile
   name: the `pai` caller should reach name validation, not `NotAuthorized`, without
   creating a job, downloading anything or starting an engine. The non-member must
   still be refused at the gate. This checks the manager path as well as policy evaluation.

## A download the instance cannot write (`PLAN.md` bugs, user 2026-12-06): built (DW1 ea9c5aee to DW7 93687fb7, DW6b 4ca56e57, DW6c 0957d233), then retired by CM8 (CM8a 6bed1b97, CM8b 00a033c0): history

The bug: a model profile with `hf-repo` answered 500 at its load, the journal reading `get_repo_commit: error: failed to write file:
.../refs/main`: the node's models folder was not writable by the instance account `private-ai`. The save had landed; only the load failed,
with a text no administrator could act on. A cached repository is no pass: online, every load of a repository writes its commit to
`refs/<branch>` (`common/hf-cache.cpp` `get_repo_commit`, `fs_write_atomic`), and a failed write lists no file.

The fix built: a probe in a child switched to the instance account (`pai-manager probe-write`), a refusal `models-dir-not-writable` of a
write that added a download source to a render, and an instance `warning` on both transports, the bff, the web and `pai instance list`.
Option G of "An instance serves only its own model profiles" then removed every download source from the renders, so the record retired
as decided there in its (10), "DW1 to DW7 and the dedup key".

What stays from it:

- `checks::DOWNLOAD_KEYS = ["hf-repo", "hf-repo-draft", "model-url", "mmproj-url", "docker-repo"]`, now the keys a model profile write
  refuses (`model-profile-download-key`). The long spellings only; llama.cpp also takes `hf`, `hfr`, `hfd`, `hfrd`, `spec-draft-hf`,
  `mu`, `mmu`, `dr` (`common/arg.cpp`), which no reader of ours models.
- The privilege drop (`group_list::probe_group_list` and the `pre_exec` order), used by the download job, the adoption, the file delete
  and the models-folder probe: a child spawned with a cleared environment, cwd `/`, and a `pre_exec` calling
  `setgroups(<getgrouplist(private-ai) plus render and video>)`, `setgid`, `setuid` in that order, the list computed before the spawn.
  `Command::uid`/`gid` are not used: with `uid` set and no groups std calls `setgroups(0, NULL)`, `CommandExt::groups` is nightly-only,
  and std runs the `pre_exec` closures after its own setuid
  ([CommandExt](https://doc.rust-lang.org/std/os/unix/process/trait.CommandExt.html); `do_exec` in
  [library/std/src/sys/process/unix/unix.rs](https://github.com/rust-lang/rust/blob/master/library/std/src/sys/process/unix/unix.rs)),
  too late for `setgroups`. The child mirrors the instance unit's credentials, not a sandbox: a unit change that adds
  `ProtectSystem=`/`ReadOnlyPaths=` must change the children too.
- How "the account can write" is tested: a real exclusive create (`O_CREAT|O_EXCL|O_NOFOLLOW`) and unlink as the account, bounded,
  failing closed. Rejected: the manager computing it from `stat`, ACLs and groups (misses read-only mounts, NFS root squash, FUSE, LSMs);
  `access(W_OK)` in the child (access(2) itself warns NFS may answer differently; on this node's ntfs3 mount with `acl` it answered "not
  writable" where real creates succeeded, 2026-12-06, [access(2)](https://man7.org/linux/man-pages/man2/access.2.html) NOTES).
- Windows: no probe. A SID-built `AuthzAccessCheck` context is less accurate than a token one
  ([AuthzInitializeContextFromSid](https://learn.microsoft.com/en-us/windows/win32/api/authz/nf-authz-authzinitializecontextfromsid),
  Remarks); the honest check is the virtual account itself, only at its own start.
- The cause of other load failures: the router's `/models` marks a failed load only with `status.failed` and `exit_code`; the cause is
  in the instance's log, which LV (the log screen) shows to an administrator. Matching the journal's text against llama.cpp's wording was
  rejected (it breaks at each release that rewords a line).

## An instance serves only its own model profiles (`PLAN.md` bugs, "every instance lists every cached model"): option G chosen by the user 2026-12-06, built (CM1 608ac301 to CM8b 00a033c0, 2026-12-06 to 2026-12-09; CM9, `PLAN.md` step 26, 2026-12-17)

**The bug** (seen 2026-12-06). The embedder instance on :8581 listed its own model and also `ggml-org/Qwen4-35B-A3B-GGUF:Q8_0`, a
repository another instance had downloaded into the shared `LLAMA_CACHE`; a request naming it would load 49 GB onto GPUs another instance
fills. **Also required** (user, 2026-12-06): deleting a model profile asks whether to delete its linked files too, on the web as `pai`
does, since with no cache folder that is how a download's files go.

**The engine's facts** (llama.cpp v1.1.1, checked 2026-12-06). The router builds its model list from the cache first, with no switch
(`tools/server/server-models.cpp` `load_models`; `tools/server/README.md` "Model sources"), at the start and at every reload;
`dedup-cache-models` only hides an entry a preset of the same router resolves to, and a hidden entry still loads. The cache is read only
where it exists (`hf_cache::get_cached_files` returns nothing for a missing folder), and `LLAMA_CACHE` is used only by downloads. The
router's download API (`POST /models` downloads into the cache, `DELETE /models` deletes a cache entry) is open to anyone who reaches an
instance's port. Upstream has no switch: #20680, #24434 (`--models-preset-only`: "will break the model download API"), #27510
(`no-cache-models`) were closed (https://github.com/ggml-org/llama.cpp/pull/24434, https://github.com/ggml-org/llama.cpp/pull/27510,
https://github.com/ggml-org/llama.cpp/issues/18609).

**Options.**

| Option | Cost and risk | Verdict |
| --- | --- | --- |
| A. Patch `0008-router-cache-models`: a preset-only `cache-models = false` in `[*]` skips the cache source and refuses `POST`/`DELETE /models` | One small patch to keep; an unknown key fails the start on an unpatched engine, so a framework that requires the patched engine; keeps `hf-repo` and the engine's download | The architect's recommendation; **not chosen** (user, 2026-12-06, for G) |
| B. A per-instance `LLAMA_CACHE` used for downloads | Each instance downloads its own copy; the models folder listing looks at the wrong folder | Rejected |
| C. `--offline`, `--models-dir` | Neither removes the cache source | Rejected |
| D. A patch switched by an environment variable | Fails open on an unpatched engine | Rejected |
| E. Hide instead of skip | A hidden entry still loads | Rejected |
| F. Delete the cache's manifests before each start | Races every download | Rejected |
| **G. The manager downloads into a staging folder and moves the files into the framework's layout; profiles name files (`model =`); every instance's `LLAMA_CACHE` is a folder that does not exist and that it cannot create** | The engine's own per-load download, its progress in `/models` and its following of a repository go; the manager rewrites `hf-repo` profiles once; `hf.rs`'s download moves into `pai-core`; DW retires | **Chosen** (user, 2026-12-06) |

**Decision (G).**

1. **No instance sees a cache.** Under the manager, `run-instance` sets `LLAMA_CACHE` to `paths::instance_cache_dir()`, a fixed path
   that does not exist inside a folder only root (SYSTEM) can write: `/var/lib/llama.cpp/no-cache` on Linux (`/var/lib/llama.cpp` root's,
   0755, by the engine's tmpfiles), `%ProgramData%\private-ai\no-cache` on Windows (the protected DACL of `MachineDataRoot`). The router
   lists no cache entry; `POST /models` fails at its first write and `DELETE /models` finds no entry: both closed without a patch. A
   section that still names a download key fails its load instead of downloading. `pai`'s own spawn (macOS) keeps
   `LLAMA_CACHE = ModelsDir`.
2. **The manager downloads.** The download child and the placement live in `pai-core` (`pai_core::hf_download`: llama-server's router
   download child, `LLAMA_SERVER_CHILD_ROLE=download`, progress on stdout, cancel by EOF keeping the partial; staging, resume, the move,
   the target-conflict rule, `mmproj_target_name`, `Category`); `pai-app` re-exports them for `pai model-profile download`. The manager
   runs a job through the hidden subcommand `pai-manager download-job` with the privilege drop to `private-ai` (cleared environment plus
   `HF_TOKEN` when the node has one), so nothing root does ever writes into the models folder, which `pai` members and the instance
   account can write (a planted link would otherwise turn a root rename into a write anywhere). Staging is `<ModelsDir>/.pai-downloads/`
   (inside ModelsDir so the move is a rename, dotted so no scan lists it; not `pai`'s desktop `.hf-staging`). One job at a time on the
   node (`download-busy`).
3. **When the move happens.** In the job, after the download child has exited and before any profile names the files, so no process
   holds them open or mapped: the Windows rename of a mapped file cannot arise.
4. **The profile.** At the job's success the manager creates the model profile itself (the job carries its name), with
   `model = <first shard>`, `mmproj` and `model-draft` with `spec-type` (`draft-mtp`, `draft-dflash` or `draft-dspark`) when fetched,
   absolute paths, in the pool listed by no instance profile. Each path the job reports must be a regular file (no link) below
   ModelsDir's four subfolders (`models/`, `mmprojs/`, `mtps/`, `dflashs/`, each `<org>/<repo>/`). A new profile is never written with
   `hf-repo`.
5. **Where it came from.** The router refuses an unknown key, so the origin cannot be a key of the section. The manager keeps
   `model-origins.ini` in the engine's config folder (written by the manager only): one section per placed model file, its path relative
   to ModelsDir, holding `repo`, `tag`, `commit` and `sidecars`. Keyed by file, not by profile, so a rename, copy or delete of a profile
   needs no prune; a row whose file is gone is ignored on read and dropped at the next write. A model profile's read answers
   `origin {repo, tag, commit}` (additive). An update offer (a newer commit) is later work.
6. **No more download keys in a write.** Every model profile write through the manager (create, save, entry) is refused when a section
   holds a key of `checks::DOWNLOAD_KEYS` or `hf-file`: `model-profile-download-key` ("download the model first").
   `ModelProfileSource::Hf` is refused the same way.
7. **The one-time adoption** (the rewrite the user accepted). For each `models--<org>--<repo>` directly in ModelsDir, as the instance
   account (`pai-manager adopt-cache`): read `refs/main`, list `snapshots/<commit>/`, resolve each link to its blob inside that
   repository's own `blobs/` (anything else refused), rename the blob to `<category>/<org>/<repo>/<snapshot name>`. A target already
   present at the same size counts as moved; any other size, a partial or a failed rename leaves that repository whole and is logged.
   Then each pool section naming the repository is rewritten (`hf-repo = R:TAG` to `model =` the first shard the tag selects, plus the
   projector those rules pair; `hf-repo-draft` with `model-draft = <file>` to the placed path; `hf-file` and `hf-repo-draft` go; an
   origin row written); a section the rules cannot resolve stays and is logged. It runs at the manager's start and before each
   `Start`/`Restart`, only for repositories no RUNNING instance's render names. Renames only. On this node it ran 2026-12-08.
8. **Deleting a profile with its files.** `DeleteModelProfileWithFilesAs(principal, id, roles, even_if_shared)` (`configure`; the plain
   `DeleteModelProfileAs` stays) and the read `LinkedFilesAs(principal, id)`: each file the section links, its role (`model` with every
   shard, `mmproj`, `draft`), path, size, the other profiles that link it, and whether the manager may delete it. The rules
   (`linked_files`, in `pai-core`): keep by default; a file another profile links is refused before anything is deleted unless
   `even_if_shared`; a split model is one entry; empty folders go only below the four subfolders. Stricter than `pai`'s: the manager
   deletes only below ModelsDir's four subfolders, a linked file elsewhere kept and reported `outside`. Order: the existing refusals
   (`model-profile-assigned`), the shared check, the section, then the files as the instance account (`pai-manager remove-files`); a file
   that fails is reported and does not bring the section back. Its origin rows go with it. A failed or cancelled job's partials are
   dropped with the job (`DiscardDownloadAs`), not with a profile.
9. **The bff.** `POST /api/downloads` (repo, the candidate's file, the sidecar kinds, the profile's name) answers 202 with the job;
   `GET /api/downloads` the jobs (state, per-file bytes, total, the error key, the new profile's id when done); `DELETE
   /api/downloads/{job}` cancels (the partial kept) or, with `?discard=1`, drops a stopped job's partials. `GET
   /api/profiles/model/{id}/files` relays `LinkedFilesAs`; `DELETE /api/profiles/model/{id}?files=model,mmproj,draft` calls the new verb
   when `files` is present, answering `{running, notConverged, removed, kept, failed}`; the web never sends `even_if_shared`: a shared
   file is shown in use and cannot be ticked (user, 2026-12-06). All through the signed-in user's `As` methods.
10. **DW1 to DW7 and the dedup key.** No render carries a download source any more, so DW3's refusal is replaced by (6) and DW4 to DW7's
   warning has nothing to report: retired in CM8 (the bus's `InstanceWarnings` gone, an earlier client reading `UnknownMethod` as no
   warnings). DW1's `DOWNLOAD_KEYS` stays (rule 6); `download_targets` and `probe-write` went, their privilege drop kept for the jobs. A
   job that cannot write its staging or a target fails with `models-dir-not-writable`. `dedup-cache-models` left the render with CM8.
11. **Security.** Before: any client of an instance's port could load any model in the models folder, download into it and delete
   another instance's files. After: it loads only what its render names; `POST`/`DELETE /models` reach a folder that does not exist.
   Downloads and deletions run as the instance account, never root; the manager writes only the pool and its records. The origin record
   is the manager's alone; the bff reads it through the profile read.
12. **What is lost** (accepted by the user): the engine's download at the first load and its progress in `/models` (replaced by the
   job's progress), following a repository (an update offer is later work), a resume across a manager restart only as `hf.rs` resumes.
13. **Windows.** Rules 1 and 6 apply, so Windows instances list no cache entry and no section downloads. The job, the adoption and the
   file deletion would run as LocalSystem in a folder every instance account can modify (`ALL SERVICES`), where a planted junction turns a
   SYSTEM write or delete into one anywhere; dropping to an instance's virtual account is not available outside its service. Decided
   (user, 2026-12-06): on Windows the three answer `not-on-this-os` until designed, the section delete working as before.
   The file deletion is designed since 2026-12-23 (CM9w below, not built).

Built: CM1 to CM8b (608ac301 to 00a033c0); the adoption ran on this node 2026-12-08. CM9 built (`PLAN.md` step 26, 2026-12-17):
under the manager `pai model-profile delete --delete-files` calls `DeleteModelProfileWithFiles` and deletes no file in the client, the
manager the one judge of a shared file ("Unattended clients" "Files on disk"). Linux only: on Windows the verb answers
`not-on-this-os` (rule 13), so the command refuses there and deletes nothing; Direct (macOS) deletes in the client as before. The review
leftovers are in `PLAN.md` "Bugs first".

### CM9w: the delete with files on Windows built 2026-12-23 (25fd7051), run on NTFS by the Windows CI 51197272851

`LinkedFiles` and `DeleteModelProfileWithFiles` (and their `As` forms) answer on Windows as on Linux: same rules, order, refusals and
wire, so no `PROTOCOL` change. It replaces rule 13 for the deletion only; the download job and the adoption stay `not-on-this-os`.

**The threat.** The manager is LocalSystem; the models folder is writable by every service account (`ALL SERVICES`, modify) and by `pai`.
A compromised llama-server may swap a folder for a junction between a check by path and a delete by path, so that SYSTEM deletes
a file elsewhere. Deleting files inside the models folder gives it nothing: it may already do that itself.

**Which identity deletes.**

| Option | Cost and risk | Verdict |
| --- | --- | --- |
| **A. The manager itself, on the handle it checked** | One small Win32 module, no process, no token. SYSTEM's rights stay, so the check must hold on the opened object, not on its path | **Chosen** |
| B. Impersonate the pipe client | `pai` opens the pipe at `SECURITY_IDENTIFICATION`: the server "cannot impersonate the client" [1]. Raising it lends the user's whole token to the pipe's server, and an `As` call's client is the bff, not the user | Rejected |
| C. A child with a lesser token | An instance's virtual account has no token outside its service; `LocalService` has no write there; a restricted SYSTEM token is more code to get right, unrunnable here, and still needs A's check against a swap | Rejected |

When step 14's P6 moves the manager to `NT SERVICE\private-ai-manager`, a member of `ALL SERVICES`, A works unchanged with less right.

**The delete of one file**, after the refusals and `contained` (which stay the first filter, and decide `deletable` and `outside`):

1. Open the path once: access `DELETE | FILE_READ_ATTRIBUTES`, all three share modes, existing only, `FILE_FLAG_OPEN_REPARSE_POINT` ("normal
   reparse point processing will not occur" [2]; a final link is opened as itself), without `FILE_FLAG_BACKUP_SEMANTICS`, which a directory needs [2].
2. On that handle: a regular file, not a reparse point.
3. On that handle: `GetFinalPathNameByHandleW` (normalized, DOS name), "the path that is returned when a path is fully resolved" [3], must
   equal the path asked, whole, from the drive letter, ASCII case and `/` or `\` aside. The flag in 1 covers only the last component, so
   a junction above the file is followed, and shows here. Comparing the whole path also covers the models folder itself and its parents.
   No match, any error, a `\\?\UNC\` answer or a `:` past the drive letter (a stream): not deleted.
4. `SetFileInformationByHandle(FileDispositionInfo)` on the same handle, which needs `DELETE` [4]; close it. The path is never used again, so a swap after
   step 1 changes nothing: the object is the one checked. A hard link planted there removes only its own name.

The emptied folders go the same way, innermost first and only below the four subfolders: empty by `is_plain_empty_dir`, opened with
`FILE_FLAG_BACKUP_SEMANTICS` added, a directory and no reparse point, the same comparison; the first that fails ends the walk. The subfolders
themselves never go. No `remove-files` child on Windows: the hidden command keeps answering `not-on-this-os`.

**Fails closed, accepted.** A models folder reached through a junction, a mount folder, a `subst` drive, a share or an 8.3 name deletes
nothing: each file is reported `failed` (`remove-job-failed`), and `ModelsDir` must name the real path. A profile spelling the models folder in another
letter case reads `outside`, kept. A read-only file fails; the attribute is not cleared.

**Who may call.** `configure`, asked before anything is read: a member of `pai` or the local system on the pipe; the bff's account for a
current member of `pai` on `As`. The listing stats the paths a profile names, as LocalSystem; `ModelInfo` already opens them for `control`, so
no new reach. The guarded call is logged as on Linux.

**A file in use.** The assigned-profile refusal comes first. Past it, a file some process holds without `FILE_SHARE_DELETE` cannot be opened for
deletion ("no process can open the file or device if it requests delete access" [2]), and a delete also fails on a memory-mapped file [5]:
the row is `failed` with Windows' own message, the others go, the section does not come back (rule 8). llama.cpp reads models through `_wfopen` and
maps them, so a loaded model is expected to answer this (inferred, not run). A holder that did share delete lets the mark succeed: the file reads
`removed` and goes when the last handle closes [5]; its folder may stay.

**Slices.**

- **CM9w-1, the manager.** `remove_files.rs`: the Windows gates of the two verbs, of `with_remove_child` and of their helpers go; `RemoveSpawner`'s Windows
  stub becomes `HandleRemover`, a `RemoveChild` running in process over a seam `open(path, dir) -> handle`, `is_at(handle, path)`, `mark_deleted(handle)`; the
  pure `same_final(asked, final)` on strings; `pai_core::linked_files` gives the folders to prune, innermost first, which `remove_empty_dirs`
  then uses too. New `windows/remove_by_handle.rs`: the three calls, `std`'s `OpenOptionsExt` for the open, so only [3] and [4] are `unsafe`.
  `windows/entry.rs` wires it. Done when, on Linux: `same_final` accepts case, `/` and the `\\?\` prefix, and refuses another folder, a prefix of
  the name, UNC, a stream and `..`; with a scripted seam a file not at its path is never marked, a failed open is reported and the rest go, the
  folder walk stops at the first failure. `cm3b_10` is replaced by its Windows opposite. The Windows glue: `cargo check` and `clippy` for `x86_64-pc-windows-gnu`.
- **CM9w-2, the proof in CI.** `remove_by_handle`'s tests (`cfg(windows)`) on real NTFS, calling the remover **without** `contained`, or its filter would
  hide the handle check: a file goes; a parent that is a junction (`mklink /J`), and a models folder that is one, leave the target's file; a file
  held open without delete sharing fails and stays; an empty folder goes, a full one and a junction stay. The fixture resolves its temporary root first (`%TEMP%` may be an 8.3
  name, which the comparison refuses). `installers-windows.yml` gains
  `cargo test -p pai-manager --lib remove_by_handle` after the build (the workflow's first `cargo test`), and a step after the web address move,
  before the second engine repair: as a fresh `pai` member, on a small file and a section the step wrote, `pai model-profile delete <id>
  --delete-files all` exits 0, section, file and repository folder gone, `models\models` standing; a second profile through a junction to a folder
  outside keeps its file. `xtask/src/ci_windows.rs` pins both. Done when a run is green.
- **CM9w-3, the words.** The docs and comments that say Windows refuses; the web's `delete-files-not-here` stays as the fallback for that refusal.

**Is it worth building before a real Windows machine exists?** Yes: the runner is real Windows with real NTFS, and what matters here (junctions,
sharing, the pipe, LocalSystem) runs there. CM9w-1 does not deploy to a user before CM9w-2 is green. **Unchecked after both:** a swap
racing the delete (argued from the handle, not raced), a file held by a real llama-server with a model loaded or only mapped, the delete from the
web UI, folders on ReFS, exFAT or a share, and a real user's machine. Microsoft's pages read do not say that marking a full folder fails: hence the
emptiness check first and the test.

**NS6w** ("Settings for PAI's own components") adds one check to this delete: the services must hold `DELETE` on the object themselves. It also rules on a link above the file that leads to a share.

Sources: [1] https://learn.microsoft.com/en-us/windows/win32/secauthz/impersonation-levels;
[2] https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew;
[3] https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfinalpathnamebyhandlew;
[4] https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-setfileinformationbyhandle;
[5] https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-deletefilew (said of `DeleteFile`; assumed for [4]).

## Live GPU memory on the node page (`PLAN.md` bugs, "the node page's stale GPU memory", user 2026-12-06): built (LM1 b3d9378c to LM5 13f882a3, 2026-12-09); superseded by the observer (user, 2026-12-11: LV "Always running, and the node's metrics"), the node read's memory removed by M7 (1528e692)

The bug: the node page's memory meter of a card always read 0, because it drew the engine probe's `--list-devices` free memory, cached
for the manager's life and read when the instances had already loaded.

**Revision (user, 2026-12-09).** A first design tied the live reading to the engine (a llama.cpp patch printing each device's bus id).
The user rejected it: memory is the host's, not an engine's, and a node will run several engines. So the meters come from the host, keyed
by PCI address, with no engine involved; the engine probe (`Devices` / `DevicesAs`, `GET /api/node/devices`) stays for placement and
the engine's device names, its `freeMib` "as of" `probedAt`.

LM1 to LM5 put each amdgpu card's VRAM on the host GPU rows of `NodeInfo` (`/api/node`). The user then moved live readings to the
observer (2026-12-11), and M7 took the memory fields off the node read again (pipe `PROTOCOL` 12): VRAM now comes only from the
observer (`/api/node/metrics` and its history, "Always running, and the node's metrics"). What holds from this record:

- **The source.** amdgpu exposes `mem_info_vram_total` and `mem_info_vram_used` ("the total amount of [currently used] VRAM in bytes")
  and, on certain server cards, `product_name` (kernel docs, https://docs.kernel.org/gpu/amdgpu/driver-misc.html), on the PCI device
  itself, `/sys/bus/pci/devices/<bdf>/`, mode 0444. NVIDIA has no such file (NVML is its source:
  `nvmlDeviceGetHandleByPciBusId_v2`, `nvmlDeviceGetMemoryInfo`), nor i915 or xe. Two identical cards are two rows by PCI address; an
  iGPU's row reads its VRAM carve-out, not the GTT it may also use.
- **Per row, a reading or a reason**, each failing closed to "no live value": `memory-no-source` (no such file: NVIDIA, Intel, unbound,
  always on Windows) or `memory-read-failed` (an amdgpu file missing, unreadable, not decimal, or used above total). A failed read never
  fails the rest of the answer.
- **Windows** (user, 2026-12-09): no live value for now. The PDH counter `\GPU Adapter Memory(*)\Dedicated Usage` with D3DKMT's adapter
  address is the candidate; DXGI's `QueryVideoMemoryInfo` is no node-wide source (its `CurrentUsage` is "the application's current video
  memory usage", https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/ns-dxgi1_4-dxgi_query_video_memory_info). NVIDIA on Linux is
  deferred the same way.
- **Security.** The reader takes the path from its own walk of `/sys/bus/pci/devices` (a kernel tree no user can write), reads 0444
  files with a 64-byte cap, and no outside text reaches the path; tests read a fixture root, never the real `/sys`.
- Tying an engine device to a host card ("ROCm1 is 0000:07:00.0"): the ruling below.

**Ruling (architect, 2026-12-23): no `pci` on the `/api/node/devices` rows now.** The node page needs none: brief 79 (4a5dceb1)
joins `/api/node`'s `pci` with `/api/node/metrics`' `pci`, two host reads, and shows a probe figure only when no card has a live
one, dated by `probedAt`. "GiB free" is left on the placement rows (`GpuSplit.tsx` and `StrataPlacement.tsx`, `memoryOf`), dated too.
- **The key would be right**, and the only one: two equal cards share a name, HIP does not number in bus order, `ROCm0` and
  `Vulkan1` can be one card. A name or an ordinal is never the join. Two rows of one card carry the same `pci`: never sum them.
- **Its cost is the filler.** `--list-devices` prints no address and the user refused a patch for it (above), so the manager would
  run a child that loads each GPU runtime and asks it (`pai-app` `hwmon/sdk.rs` has the code, uncalled; the manager cannot link it).
- **If the user wants it live on the placement rows**, one slice: that child moved to `pai-core` and run by the manager beside its
  probe; `DeviceInfo.pci`, the full sysfs form `0000:03:00.0`, else `""` on D-Bus and `null` on the pipe and the route, a new
  `PROTOCOL`; `null` for a whole backend unless its ids and names equal the probe's, and always on Windows. The page takes the live
  figure only when `pci` matches a card with a reading AND the totals are equal (an iGPU's engine total counts GTT, sysfs its
  carve-out); a `null`, a CUDA card (`memory-no-source`), a 503 keep the probe's dated figure. Files: `sdk.rs`, `client.rs`,
  `client/{dbus,pipe}.rs`, manager `service.rs`, `dbus.rs`, `pipe.rs`, bff `node.rs`, `GpuSplit.tsx`, `StrataPlacement.tsx`.

## BLs: a start that fails at once is reported as failed (`PLAN.md`, seen live 2026-12-11): built on Linux (BLs1 c3ea70a4 to BLs5e 07a47105, BLs4r 584ab6c2, 2026-12-11); BLs6 (Windows) designed, not built

**What was seen.** Four `start` calls of an instance logged `outcome=ok` while each run exited about 200 ms after
systemd's `Started` line with `E srv start: couldn't bind HTTP server socket, hostname: ::, port: 8580` (Strata held
`0.0.0.0:8580`). A healthy router start takes 2.0 s from `Starting` to `Started` on this node.

### The cause, traced

1. **The manager only queued the job** (`StartUnit`/`RestartUnit`, mode `replace`, the job path dropped) and logged
   `outcome=ok` for any queued job.
2. **Readiness was not the instance's.** The unit is `Type=exec` with `ExecStartPost=pai-manager wait-ready %i`, so the
   start job ends only when `wait-ready` exits (systemd.service(5)). `wait-ready` counted the first `200` of
   `GET /health` on the launch's host and port, polled on loopback for `--host ::`: Strata's listener answered that `200`
   before llama-server tried to bind, so the job ended `done` and the engine died after.
3. **No reason travelled**: a `ServiceError` became 502 `client-service-failed` with no detail, the state was a bare
   `UnitState`, and the unit's journal is readable only by root and `systemd-journal`, `adm`, `wheel`.
4. **Windows** answers once `StartServiceW` returns, the state still `SERVICE_START_PENDING` ("StartService does not wait
   for the first status update", https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-startservicew,
   Remarks); `instance_main` reports `SERVICE_RUNNING` as soon as llama-server is spawned, so Windows has no readiness
   check at all (BLs6 below).

### Decisions (user, 2026-12-11)

1. **No call blocks on the job** (the user's words: "there is an intermediate state, starting; in any case the interface
   and the managers should have all asynchronous calls and should never block waiting for something"). Start and Restart
   answer as soon as the job is queued, with the instance in `starting`; the state read then reads `running` or
   `failed` with the reason, and the page follows it with the polls it already runs. A first draft's bounded wait is
   withdrawn.
2. **Whoever may start the instance sees the engine's error line.**
3. **No port check before the start for now**: the engine's line says "port in use".

### Options

**(1) How the manager learns the outcome without blocking a call.**

| Option | What it does | Costs and risks |
| --- | --- | --- |
| **(a) Honest readiness, and the unit's own state is the record** (taken) | `wait-ready` counts a `200` only when the listening socket on the launch's port belongs to `$MAINPID`; the state read answers what systemd holds: `activating` while the start job is queued or running, `active` only after owned readiness, `failed` otherwise | No thread, no subscription, no record of ours that can drift from systemd's; survives a manager restart; one extra property read (`Job`) per state read |
| (b) A follower in the manager | (a) plus a `JobRemoved` subscription and an in-memory `starting/running/failed` map | A second copy of systemd's state: lost at a manager restart, wrong if another client cancels a job, one more thread; its only gain is the end of each start in the log of who acted (open question 1) |
| (c) Settle check | queue, sleep about 2 s, read `ActiveState` | A heuristic: an engine that dies at 2.1 s passes |

**(2) Where the reason comes from.** The unit's result and code, keyed, plus the engine's FIRST `E` line of that run, as
data (the later ones are its consequences, `exiting due to HTTP server error`). llama.cpp's log prefix is on by default,
so every engine line reads `<M.ss.mmm.uuu> <L> <text>` (`common/log.cpp`); the run is the journal match
`_SYSTEMD_INVOCATION_ID=<the unit's InvocationID>` (systemd.journal-fields(7),
https://www.freedesktop.org/software/systemd/man/latest/systemd.journal-fields.html). Rejected: the keyed result alone with
a `journalctl` command to run, which leaves the user opening a terminal to learn "port in use".

### Design (Linux as built; Windows designed)

1. **Readiness that belongs to the instance (Linux `wait-ready`).** A round counts ready only when the `200` came AND a
   listening TCP socket on the launch's port is one of `$MAINPID`'s descriptors: the inodes of the `LISTEN` rows (state
   `0A`) in `/proc/net/tcp` and `/proc/net/tcp6` matched against the `socket:[<inode>]` links of `/proc/<MAINPID>/fd`
   (proc(5), https://man7.org/linux/man-pages/man5/proc.5.html; `wait-ready` runs as the unit's `User=`, the engine's own
   account). A foreign listener's `200` is a round not ready; the engine's exit makes the next argv read fail, so
   `wait-ready` exits 1 (`ReadyFailure::NoPort`) and the unit fails within one 2 s interval. While `wait-ready` runs the
   unit is `activating` (org.freedesktop.systemd1(5),
   https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html).
2. **Start and Restart answer at once.** `Manager::start`/`restart` keep their gates and checks, call `ResetFailedUnit`
   (the previous run's `failed` is cleared, and five failures in 10 s do not refuse the next click with
   `start-limit-hit`), queue the job under `writing`, and answer: `outcome=ok` means "queued". What the call can know at
   once still refuses at once (authorization, the re-key, no model profiles, systemd refusing to queue).
3. **`starting` on the state read.** `SystemdService::status` reads the unit's `Job` property beside `ActiveState`: a
   queued `start` or `restart` job reads `Activating` even while `ActiveState` is still `inactive` or `failed`, so the read
   straight after the call never shows the state before it. A restart's stop (the snapshot save) reads `deactivating`.
   The wire name stays `activating` (the page's "Starting").
4. **The reason of a failed run.** `UnitFailure { result, code, line }`: the `Service` interface's `Result` and
   `ExecMainStatus`, and `line`, the first `E` line of the run (a `journalctl _SYSTEMD_INVOCATION_ID=<hex> -o cat
   --no-pager` child, at most 2 s and 64 KiB read, stripped of timestamp and level, control characters removed, cut at
   300 characters, masked as "The lines" below). The read `InstanceFailure(id)` / `InstanceFailureAs(id, principal)`
   answers, for an instance whose state is `failed`, `{key: "instance-start-failed", args: [display name, reason]}`, the
   reason the line when there is one, else `instance-failed-exit-code` `[code]`, `instance-failed-signal` `[signal]`,
   `instance-failed-timeout`, `instance-failed-other` `[result]`. It needs `control` (decision 2; the unauthenticated
   `Status` hands out no journal line). Cached per `(id, InvocationID)`, so a polled page costs one journal read per
   failed run. PROTOCOL 11. A crash an hour after the start reads the same way.
5. **The bff and the page.** `GET /api/instances` rows carry `failure: {key, args} | null`, asked only for `failed` rows;
   `POST .../start|restart` answer 204 at once. The page reads `Starting`, then `Running`, or `Failed` with the reason
   (instance page, Overview tile, run alert); `activating` is not settled. `pai server start` says the instance is
   starting; `pai server status` shows `failed` with the reason.
6. **What bounds `starting`.** `wait-ready` gives up at `WAIT_READY_DEADLINE` (600 s) and exits 1; the unit's
   `TimeoutStartSec=11min` is the backstop; either ends in `failed` with `Result` `exit-code` or `timeout`. No new bound.
7. **Windows (BLs6, designed, joined with BL3d; type-checked, Windows CI where named).** No manager call changes:
   `StartServiceW` already returns at `SERVICE_START_PENDING` and the restart already starts from a thread.
   `instance_main` reports `SERVICE_START_PENDING`, raising its checkpoint every 2 s within a 10 s wait hint, until the
   router answers `200` with its listening port owned by the child (`GetExtendedTcpTable` with
   `TCP_TABLE_OWNER_PID_LISTENER`, AF_INET and AF_INET6,
   https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedtcptable), then `SERVICE_RUNNING`;
   a child that exits first ends in `SERVICE_STOPPED` with its code as today (read as `Failed`); a router not ready at the
   same 600 s deadline is killed and stopped with a failure code. `InstanceFailure` there reads the service-specific code
   and the first `E` line of `%ProgramData%\llama.cpp\logs\llama-server@<id>.log` (this run's file: the previous run is
   `.previous.log`). Between a restart's stop and its delayed start `ScmService::status` answers `Activating` while the
   restart gate (`RestartGate`) holds a pending start for the id. Unverified: whether the SCM delivers
   `SERVICE_CONTROL_STOP` to a service in `SERVICE_START_PENDING` that lists `SERVICE_ACCEPT_STOP` (the SERVICE_STATUS page
   does not say, https://learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_status); the CI run checks a
   Stop during the pending window.

### Trust boundaries and what fails closed

- `start`/`restart` cross the same boundary as before (D-Bus or the pipe, `control`, or the `As` pair). The new data
  leaving the manager is one engine line of a failed run, from a journal the caller may not read; `InstanceFailure` gives
  it only to a caller who may `control` the instance, or to the bff for a current `pai` member. On Windows that log is
  already readable by Users. An attacker who can start an instance learns the engine's first error of a run: a path, an
  address, a device name.
- The line is engine output: control characters stripped and length capped before it enters the answer, so it cannot
  forge a second line in the bff's stderr or the page.
- Fails closed: a foreign listener never makes an instance `running`; a journal read that fails or finds no `E` line
  still answers the keyed result and code; a `Job` read that fails answers `ActiveState` alone.

Keeps the verbs, their gates, the run routes and their 204; the unit file does not change (`wait-ready` is the
framework's). No drawn view changes.

### Slices

Built: BLs1 to BLs5e and BLs4r (c3ea70a4 to 07a47105, 584ab6c2). Open: **BLs6** (Windows, with BL3d): design 7 above.
Red: the pure decision functions (pending, running, stopped with code, deadline) in `windows.rs`. Done when the type check
is green and a CI step starts an instance whose port a test listener holds and reads `failed` with the reason.

### Still open (recommendation first)

1. The end of each start in the log of who acted: (a) no, systemd's journal of the unit records it (`Started` or `Failed
   with result`), and the log of who acted keeps recording what was asked; (b) yes, which needs option (1b)'s
   `JobRemoved` follower, whose record is lost at a manager restart.

## DV: a server profile's `Devices` overrides each model's `device` unseen (`PLAN.md`, seen live 2026-12-11): fixed, `Devices` now bounds each model's `device`; built (DV1 ce78ccec, DV1b 947149db and 22821b25, DV2 c7051ac3 to 988132f2, DV3 c1cbf4d7; 2026-12-11)

**What was seen.** An embedder's entry pinned `device = ROCm1` with `split-mode = none`; its server profile set
`Devices = ROCm0,ROCm1`; the router ran with `--device ROCm0,ROCm1`, and llama-server loaded the embedder on ROCm0.

**The cause.** llama.cpp's router cascades `[*]` into each preset, then overlays its own CLI args on every model preset
(`preset.merge(base_preset)`, `tools/server/server-models.cpp`; `common_preset::merge` overwrites every option the router
has, and `unset_reserved_args` does not drop `device`), so every child got the router's device list. "Resources belong to
the server profile" had decided that `Devices` wins; since IP3b the instance profile's entry page edits `device`, a value
the engine never used whenever the server profile set `Devices`. The router does not need `--device` otherwise: its
memory accounting reads the devices each child reports (`server-models-sched.cpp`).

### Options

| Option | What changes | Costs and risks |
| --- | --- | --- |
| **(a) `Devices` becomes each model's default and bound, set in the render, not on the router's argv** (taken) | The instance's launch stops passing `--device`; the render writes one `device` line per section: the model's own pin when it lies inside `Devices`, else `Devices`; the entry save refuses a new pin outside | The pin works as the page promises; the bound holds. Loses the router-start check: a vanished GPU fails each model's load instead of the instance's start. Takes effect at each instance's restart |
| (b) Refuse a pin while `Devices` is set | The entry save refuses `device` unless `Devices` is unset | The user's case (embedder on ROCm1, the chat model on both, one instance) is impossible without losing the bound |
| (c) Say it on the page only | A note that the server profile's GPUs win | The picker stays a dead control |
| (d) Patch llama.cpp so the router does not overlay a preset's `device` | One line in `server-models.cpp` | A patch kept against every release, for behaviour upstream wants ("so that e.g. `llama-server --temp 0` is honoured by all child processes") |

### Design (a), as built

1. **The render.** The manager's `render_instance` passes `pai_core::assign::render_profile`'s text to `with_devices`
   (`crates/manager/src/manager/service.rs`) with the `Devices` of the instance's server profile (resolved through
   `paths::instance_server_profile`). `Devices` unset or blank: the render is unchanged, byte for byte. With a value,
   each rendered section gets exactly one `device` line: the effective pin (the section's own, else the pool `[*]`'s)
   when it lies inside `Devices` (case-insensitive, `checks::devices_outside`, `none` counting as inside any set) and
   `checks::device_list` accepts its shape; else `Devices` itself. So a model with no pin gets the server profile's
   GPUs, a pin inside works, and a pin outside, or one llama-server would refuse (an empty entry, `none` beside a GPU,
   `CPU`), renders as `Devices`: it cannot escape the bound and does not break the load (fails closed).
2. **The launch.** `instance_command` builds the router's argv without `--device`; the macOS direct launch (`pai` with
   `server.ini`, no render) keeps it, since nothing else carries the GPU set there. `Devices` means "the GPUs every model
   of the instance may use, and the GPUs of a model that names none".
3. **The check: only at the entry save, only a changed value.** `check_entry_device_bound` refuses a NEW `device` value
   outside the `Devices` of the entry's instance profile's one server profile, before `write_entry_section`. An equal
   value passes, so a pin saved outside before DV1 (decision 2), or left outside by a later narrowing, is never
   re-refused when another key of the entry is saved. `Devices` unset, or a server profile file missing or unreadable,
   bounds nothing. Not judged at a server profile save that narrows `Devices` nor at an instance profile switch: both
   are legitimate changes of the set; the pin then renders as `Devices` and the page flags it. The refusal is
   `model-profile-device-outside`, values `[model label, holder, "device", value]`, the holder the instance profile's
   name (else id) at the entry save and the instance at the render check, its field the entry key (988132f2).
   `check_pair_devices` keeps judging `device-draft`, `mmproj-device` and `override-tensor`, which the render does not
   bound.
4. **The page.** The entry page's GPU picker offers only the server profile's GPUs; no pick reads as all of them; a saved
   pin outside the set shows a note that the server profile's GPUs are used instead.

**Trust boundaries.** None move: the server profile and the entry are written under `configure`/`tune` as before, the
render is the manager's. The bound is enforced at render time by the manager instead of by llama.cpp's overwrite: a
hand-edited pool or entry naming a GPU outside `Devices` still renders `Devices`. A device the node lost fails the model's
load (the router's `/models` shows it failed) instead of the instance's start.

### Decisions (user, 2026-12-11)

1. The meaning of `Devices`: (a), the GPUs every model of the instance may use and those of a model that names none (the
   allowed set and the default); a pin inside the set works. Not (b), a pin refused while `Devices` is set.
2. A pin saved outside the set before this change: (a), rendered as the server profile's GPUs and flagged on the page.
   Not (b), refused at the manager's start.

### Decision (architect, 2026-12-11, after DV1's review; within the user's two decisions)

3. Where `device` is refused: only at the entry save, only a changed value, against the one server profile of the
   entry's instance profile (design 3). Weighed: (i) that rule, the saver told at once; (ii) refuse nothing and rely on
   the render and the page's flag, but the API then accepts a value the engine does not use, the very defect DV closes;
   (iii) also refuse at a narrowing server save and at a switch, which needs a baseline across the pool, the record and
   every server file, and blocks a legitimate change of the set on a pin made elsewhere. (i) taken. A `none` pin counts
   as inside any set (CPU only escapes no bound): the user may overrule it.

## LV: the log screen, read by a small observer service (`PLAN.md` "LV", user 2026-12-11): built (LV1 615042c8 to LV8 60a389ff, the screen in 286dd3c9, 2026-12-11 and 12); the observer always runs and takes the node's live metrics ("Always running, and the node's metrics" below); LV6's Windows CI step open

The requirement (user, 2026-12-11): a log screen in the web UI for members of `pai` only, showing four logs: each
instance's engine log, the gateway's request log, the manager's log of who acted and the web service's own log; the last
500 lines, then new lines live behind a Follow switch, a text filter and a Download button. The user added the same day:
the manager must not be weighed down by logs (no long calls or streams held by it for every open log screen), with a lean
toward a small dedicated reader, which could also serve monitoring metrics.

This section supersedes slice 4 of "Monitoring and log consultation" (`ReadLog` / `ReadLogAs` in the manager) for the
local node; its sampler is re-homed here ("Metrics in the observer").

### The logs and what they carry

- **Where.** Linux: each log is the journal of its unit (`llama.cpp@<id>.service`, `private-ai-gateway`,
  `private-ai-manager`, `private-ai-bff`), readable by root and the groups `systemd-journal`, `adm`, `wheel`, which "can
  read all journal files" (journalctl(1), https://www.freedesktop.org/software/systemd/man/latest/journalctl.html); the
  bff's account is in none. Windows: the instance's `%ProgramData%\llama.cpp\logs\llama-server@<id>.log` and its
  `.previous.log`, the manager's `%ProgramData%\private-ai\logs\private-ai-manager.log` and `.previous.log`
  (`FileActionLog`, 10 MiB), both folders read by `BUILTIN\Users`; no gateway package on Windows (GW8); the Windows bff
  writes no log.
- **Content.** Engine: llama.cpp's `<M.ss.mmm.uuu> <L> <text>` lines, `L` in `I`, `W`, `E`, `D`; in router mode a
  child's line arrives as `[<port>] <the child's line>`; plus `pai-manager run-instance` / `wait-ready` lines and
  systemd's. Request and response bodies, so prompts, are written only at debug level (`SRV_DBG`, `LOG_DBG`, verbosity 5);
  the framework launches with `-lv` from `LogVerbosity`, default 4, so a shipped instance writes none (not proven for
  every line of llama.cpp). Gateway: one JSON line per request, key texts and 64-hex runs redacted, never the prompt, the
  reply or a key ("The request log"); it carries client addresses and user agents (personal data). Manager:
  `action=.. target=.. caller=.. principal=.. account=.. outcome=..` ("never a password, never file contents") plus error
  lines. bff: error lines and systemd's.
- **Volumes** (this node, the 24 h to 2026-12-11): every `llama.cpp@*` 4 157 lines, 549 KB, a peak of 384 lines in one
  second (a model load); the other three under 500 lines and 75 KB each. `journalctl -u 'llama.cpp@*' -o json -n 500`:
  0.10 s wall, 0.02 s user CPU; a waiting `journalctl -f`: 44 MB RSS, mostly mapped files. The bytes are small; what costs
  is held calls, threads and children.

### Who reads: the options

| | (a) The manager only authorizes | **(b) A small observer service** (taken) | (c) The bff in `systemd-journal` | (d) The manager reads and follows |
| --- | --- | --- | --- | --- |
| Shape | `MayReadLogsAs(principal)` answers a short-lived grant; someone else reads | `pai-manager observer`, its own account in `systemd-journal`, answering the bff only; reads, follows, masks | the bff runs `journalctl` itself | `ReadLogAs(log, cursor, wait)` long-polled, or polled |
| Manager load per follower | one call per stream open; the reading is still in (b) or (c) | none | none | one blocking thread and one `journalctl` child held per wait; on Windows one pipe thread per held call; polled, 2% of a core per watched log at 1 s, in root |
| Reads the manager's log when the manager is down | no | yes | yes | no |
| Who parses untrusted engine text | the reader | an account with no network and no right but the journal | the network-facing bff | root |
| Blast radius of a compromise | as the reader | the observer: the whole system journal, but no network, reachable only by the bff's account. The bff: the four masked logs | an RCE in the bff reads every unit's journal (other users' sessions, `sudo` lines, SSH logins) | root's |
| Test effort | highest (grant, expiry, replay, and the reader) | moderate | low | moderate |

**Taken: (b)** (user, 2026-12-11). It keeps the manager out of logs (no verb, no PROTOCOL change), moves the parsing of
engine output out of root, keeps the bff's account free of the journal, and reads the manager's log when the manager is
down. Its cost, one more unit and account, is kept small by a role of the same binary (the director's precedent, Part 2,
"One binary, two roles").

### The observer (Linux)

- **Role and binary.** `pai-manager observer`, a subcommand of the same binary; a role chosen by subcommand, never by a
  config key. At euid 0 it refuses to start. It shares `pai-core` (masking, framing) and `accounts::group_names`.
- **Account and groups.** Static system user `private-ai-observer` (sysusers in `-core`, no home, no shell), its unit
  `SupplementaryGroups=systemd-journal`. No other group: not `pai`, not `private-ai`, not `render`/`video`.
- **Units, in `-core`.** `private-ai-observer.socket`: `ListenStream=/run/private-ai-observer.sock`,
  `SocketUser=private-ai-observer`, `SocketGroup=private-ai-bff`, `SocketMode=0660`, `Accept=no` (systemd.socket(5),
  https://www.freedesktop.org/software/systemd/man/latest/systemd.socket.html); the fd taken from `LISTEN_FDS` /
  `LISTEN_PID` at fd 3 (sd_listen_fds(3), https://www.freedesktop.org/software/systemd/man/latest/sd_listen_fds.html).
  `private-ai-observer.service`: `User=private-ai-observer`, `ProtectSystem=strict`, `ProtectHome=yes`, `PrivateTmp=yes`,
  `PrivateDevices=yes`, `PrivateNetwork=yes` (a socket from a .socket unit is allocated in the host's network namespace,
  systemd.socket(5)), `RestrictAddressFamilies=AF_UNIX`, `NoNewPrivileges=yes`, `MemoryMax=256M`, `TasksMax=64`; enabled
  and always running, no idle exit (user, 2026-12-11, "Always running, and the node's metrics" below). The bff reaches
  the socket under its own `ProtectSystem=strict` (a connect to a socket inode is not a write to a read-only mount).
- **Who may connect.** The socket's mode lets only root and the group `private-ai-bff` connect; the observer also checks
  `SO_PEERCRED`'s uid against `private-ai-bff`'s (unix(7), https://man7.org/linux/man-pages/man7/unix.7.html) and closes
  any other peer before reading a byte.
- **Who may read.** Each request names the principal (the session's user, as the `As` verbs); the observer answers only
  when that user is a current member of `pai` (`group_names`), else `not-authorized`, which the bff maps as every manager
  refusal (403 ending the session). A follow re-checks the membership every 60 s and closes the stream on a loss. A
  compromised bff reads the four masked logs, nothing more.
- **Protocol.** The manager pipe's framing (u32 little-endian length, a JSON body of at most 1 MiB,
  `pai_core::client::pipe`). One request per connection; a line is always `{"text": <string>, "time": <whole seconds
  since the Unix epoch, UTC> | null}` (`time` from the entry's `__REALTIME_TIMESTAMP`):
  - `{"Tail": {"log", "principal", "lines"}}`, `lines` 1 to 10 000 (500 for the screen, 10 000 for the download), answers
    one or more frames `{"lines": [..]}` in log order, each at most 1 MiB once escaped, the LAST one also carrying
    `"cursor"` (the last entry's, `null` for an empty log), `"truncated"` and `"done": true`, then closes. Every tail ends
    with exactly one `done` frame, an empty log included (`{"lines": [], "cursor": null, "truncated": false, "done":
    true}`).
  - `{"Follow": {"log", "principal", "after"}}` answers a `{"heartbeat": true}` frame first (the bff's stream waits at most
    10 s for a first frame, LV5c a3d7fbf0), then a frame `{"lines": [..], "cursor"}` per journal entry as it arrives (at
    most 200 lines and 1 MiB a frame), a heartbeat every 15 s on a quiet log, until either side closes, the membership is
    lost (a `not-authorized` frame) or the child ends. No batching and no `gap` in the observer: a slow bff blocks its
    write and so `journalctl -f`'s pipe; the 250 ms batching and the `gap` are the bff's SSE side.
  - A refusal is one frame `{"error": <key>}`: `log-bad-request`, `log-bad-cursor` or `not-authorized`.
  - `log` is an enum: `{"instance": "<id>"}`, `"gateway"`, `"manager"`, `"web"`. The id must pass
    `paths::valid_instance_id` (1 to 32 of `[a-z0-9-]`, first alphanumeric), so the unit name is never a `journalctl -u`
    pattern. No path, unit name or option ever comes from the client. An id that names no instance reads an empty journal;
    the bff answers 404 before asking for an id its instance list does not hold.
- **The read: `journalctl` with a fixed argument vector** (no shell, `/usr/bin/journalctl`): `-u <unit> -o json
  --output-fields=MESSAGE,PRIORITY --no-pager -q` plus `-n <lines>`, `--after-cursor=<c>` or `-f`, each cursor one argv
  element. A cursor is journalctl's own `__CURSOR` (its format "private and subject to change"), accepted back only up to
  512 bytes of `[A-Za-z0-9=;_-]`, else `log-bad-cursor`. Keeping the journal's cursor keeps the positions a future
  collector speaks. Rejected: `sd_journal` through libsystemd FFI (sd-journal(3)), one more C dependency (LGPL-2.1-or-later)
  for a reader the measured 0.02 s child already serves. `MESSAGE` that is not printable UTF-8 arrives as a byte array and
  is decoded lossily before the masking.
- **Bounds.** At most 16 connections (one more is closed at accept); a follow line of journalctl's JSON at 64 KiB (a
  longer entry dropped whole); each shown line cut at 2 048 characters after masking; a tail at `lines` shown lines and
  5 MiB of text, the newest kept, read as a stream into a capped queue so a connection holds at most the 5 MiB of text
  (`truncated` when a cap or the 5 s kill of the tail child cut it). 16 connections stay under `MemoryMax=256M`.

### The lines: dropped, cleaned, masked (one function in `pai-core`, `log_view`)

Every log goes through the same steps, in this order; the Windows reader uses the same function.

1. **Dropped, engine log only: debug lines.** A line whose llama.cpp level is `D`, with or without the router's
   `[<port>]` prefix, and every following line with no llama.cpp prefix until the next prefixed line (a multi-line debug
   message continues unprefixed). This keeps prompts out even when an administrator sets `LogVerbosity = 5` or
   `verbose`; no setting is refused for it (user, 2026-12-11).
2. **Cleaned**: escape sequences and control characters out, so no line forges another in the page or the download.
3. **Masked**: `mask_secrets` (URL userinfo dropped; the value of `api_key=`, `token=`, `key=` replaced by `***`), the
   gateway's `redact` (key texts `pai_<8hex>_<64hex>`, any run of 64 lowercase hex), and the value after `Bearer ` and
   after `Authorization:`. The boundary before a name excludes ASCII alphanumerics and `_`, so llama.cpp's `size_key=32`
   stays readable (user, 2026-12-11; BLs's failure line shares the rule).
4. **Cut** at 2 048 characters.

What each log keeps: the engine's `I`, `W`, `E` lines and our own and systemd's; the gateway's whole JSON lines (client
addresses and user agents included: an administrator's view, as journalctl already shows them to `adm`); the manager's
records and errors; the bff's lines. Never shown: prompts and replies, key texts, URL passwords, token values.

### The bff: routes, follow, download

All behind the session and the `Host` guard; `{log}` is `instance/{id}`, `gateway`, `manager` or `web`.

| Route | Session | Answer |
| --- | --- | --- |
| `GET /api/logs/{log}` | `current` (opening the screen or switching log is the user's act) | `{lines: [{time, text}], cursor, truncated}`, the last 500; `time` UTC text (`2026-12-11T09:14:03Z`) or `null`, `cursor` the done frame's (the stream's `Last-Event-ID` start) |
| `GET /api/logs/{log}/stream` | `peeked`, then `alive(id)` at each batch and every 15 s | `text/event-stream`: `event: lines` with `id:` the batch's last cursor, `event: gap`, `event: restarted` (Windows: a new run's file), a comment every 15 s; `Last-Event-ID` resumes after that cursor (HTML standard, server-sent events, https://html.spec.whatwg.org/multipage/server-sent-events.html) |
| `GET /api/logs/{log}/download` | `current` | `text/plain; charset=utf-8`, `Content-Disposition: attachment; filename="<log>-<host>-<UTC>.log"`, `Cache-Control: no-store`; the same masked lines asked as `lines: 10000`, one per line as `<UTC time> <text>`, at most 10 000 lines or 5 MiB, a last line saying so when cut |

- **Follow never renews the session.** The stream ends when `alive` turns false (sign-out, the 30 min idle, another
  route's refusal) or when the observer refuses the principal (403, the session ended), so a Follow left on in an idle
  tab ends with the session. The page closes the `EventSource` while the tab is hidden and reopens it with
  `Last-Event-ID` (`fe/DESIGN.md` section 6).
- **Limits**: 2 streams per session (a third is 429 `log-streams-full`), 8 per bff; each stream's buffer 1 000 lines, a
  slow browser past it gets `gap`. One upstream `Follow` per stream (each principal checked by the observer on its own
  connection).
- **The filter is the page's**, over the lines it holds: no server-side `--grep` (a client pattern in the reader's argv,
  and PCRE's cost). The download is the whole bounded masked log, not the filtered view (user, 2026-12-11).
- **Failures**: 503 `log-unavailable` when the connect fails (no socket, refused, denied) or no `done` frame came within
  the bound; 404 `log-unknown` for a `{log}` that is none of the four, and for an instance id not in the manager's list read
  as the signed-in user (`InstancesAs`, its failures mapped as `GET /api/instances` maps them), the observer then not
  connected; 403 `session-not-administrator` ending the session on `not-authorized`; 502 `client-other` for any other
  error frame, an unreadable frame, or a close before the `done` frame; the observer's detail never in the body;
  `log-bad-cursor` 400 on the stream only. The keys are raw wire keys of the bff (`logs.rs`, `logs_file.rs`), in neither
  `checks.rs`'s list nor `cli.toml`; the web UI words two of them, `api-log-unavailable` and `api-log-unknown` in `en_US.json`.
- **Where and how long.** The socket path is a constant in the bff, never a `bff.ini` key; the bound is 10 s for the whole
  answer, connect to `done` (the observer kills a tail child at 5 s and answers its partial; a 5 s bound in the bff would
  race that kill), and 10 s to a stream's first frame, which the opening heartbeat meets.
- **The gateway's log, Linux.** No 404 and no manager call: a gateway never installed reads an empty journal. Whether the
  page lists it is the web UI's, from `GET /api/gateway`'s `installed`.

### Windows (type-checked; nothing ran on Windows)

No observer: the two logs that exist are files every local user already reads (`BUILTIN\Users`), and every web user is a
local account (sign-in is `LogonUserW`), so the bff reading them itself widens nothing. As built (LV6, LV6b 57c9d10f,
LV6c 0cc1a449): `crates/bff/src/logs_file.rs` and the `cfg(windows)` routes of `crates/bff/src/logs.rs` read an
instance's two engine log files read-only, sharing read and write, with the observer's routes, answer shapes and session
rules. The cursor is `<file id>_<offset>[;d]` (the file index from `GetFileInformationByHandle`, the offset after the last
complete line; `;d`: the read ended inside a debug body, so the next read drops its leading unprefixed lines, and a tail
region not reaching the file's start enters with the dropping on). Both read caps are 16 MiB; a partial line longer than
the cap is skipped, marked by `gap`. A follow polls once a second and says `restarted` (its own SSE event, ahead of `gap`
and `lines`) when the file id differs or the file shrank; a `NotFound` is retried for at most 5 minutes, then the stream
ends and a reconnect is 404 `log-unknown` while the file stays gone. Lines go through `log_view` with `time` `null`
(llama.cpp's stamps are relative). The gateway, manager and web logs answer 404 `log-unknown` on Windows until GW8 and a
bff log file exist. The debug drop is a display filter there, not an access control. Open: LV6's Windows CI step (the
read through `/api/logs/instance/{id}`, and whether `NT SERVICE\private-ai-bff`'s token holds `BUILTIN\Users`; if not,
the framework MSI grants that SID read on the two `logs\` folders with `util:PermissionEx`).

### Who may read which log

Only `pai` members, every log, on both systems (decided by the coordinator 2026-12-11, open to the user): a desktop user
with `control` outside `pai` gets no engine log through any client. `control` is given to every active-session user
without a password, and the engine log carries paths, addresses, model names and more at a raised verbosity; BLs's one
masked failure line stays the only engine text `control` gets. Such a user in `adm` reads the journal anyway, by the OS's
rule.

### Metrics in the observer

The observer is the node's one observability service for the sources that need no root and no network:

| Metric source | Where |
| --- | --- |
| 13d's sampler and history ("Monitoring and log consultation") | **here** (user, 2026-12-11), as designed in "Always running, and the node's metrics" below |
| LM's live VRAM | **moved here** (M7 1528e692): `NodeInfo` keeps its facts (driver, versions) |
| The gateway's `GET /metrics` (GW4m) | **stays in the gateway**: its counters live in the relay; the observer neither scrapes nor proxies it |
| Instances' `/slots`, `/metrics` | **not now**: reading an instance's port needs the host's network, which would cost the observer `PrivateNetwork=yes`; the gateway already sees every request's timings |
| A Prometheus scrape of the node's metrics | later, as a **second socket unit** on `127.0.0.1` passed in like the first (the process keeps `PrivateNetwork=yes`), its authentication decided then; the bff-only socket is not opened to it |

In step 14 the director reaches a node's observer through the node's manager or its own mTLS endpoint, decided with
Part 2.

### What stays in the manager

Everything that writes or controls; `Authenticate`; the `As` gate; BLs's `InstanceFailure`; `NodeInfo`'s static facts; the
engine probe (`Devices`, the memory check before a start); the instances' state, convergence and failure reasons; the
models folder. The manager has no log verb, no follower and no sampler.

### Trust boundaries

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Browser to bff | the session (a `pai` member), the `Host` guard | with a session: read the four masked logs, 2 streams | 401; a dead session ends the stream |
| bff to observer | socket mode 0660 group `private-ai-bff`, then `SO_PEERCRED` uid | as the bff: name any current `pai` member, read the four masked logs; no other unit, path or option | peer closed; `not-authorized` for a non-member; 16 connections |
| Observer to the journal | its account in `systemd-journal` | a compromised observer reads the whole system journal, with no network, no device, no write, its only peer the bff | a child past 5 s killed; caps |
| bff to the files (Windows) | its service SID, read only | what every local user already reads | read refused: 503 |

### Amended after the built observer met LV4's tests (architect, 2026-12-11; within the user's decisions)

The first observer sent `{"text"}` lines with one top-level cursor, refused `lines` over 500 and had no `done`; LV4's tests
asked `lines: 10000`, several frames and a `done`. Decided, and written into the sections above:

1. **Line shape `{text, time}`, no per-line cursor or id**: one cursor per answer and per follow frame is all the resume
   needs, and a per-line cursor (about a third of the JSON) buys nothing. `time` is added because the manager's records
   carry no time of their own. Rejected: the observer formatting the time (a calendar in security code; the bff has
   `utc_text`).
2. **Download: one request, `Tail` with `lines` up to 10 000, multi-frame with a final `done`.** Rejected: a separate
   `Download` request (a second path to test and bound) and single-frame tails (1 MiB cannot hold 5 MiB).
3. **"No answer within the bound" means no `done` frame within it**; a connect refused or denied counts as missing.
4. **The gateway's log has no 404 on Linux**: the bff cannot know "installed" without a manager call, and an empty or old
   journal is the truthful answer.
5. **Socket `/run/private-ai-observer.sock`, a constant; the bound 10 s for the whole answer**, not 5 s.
6. **The instance list is `InstancesAs`, read as the signed-in user.**
7. **`crates/bff/tests/lv4_logs.rs` is `#![cfg(unix)]`**: LV6 is the Windows reader, tested on its own.

**Decided by the user (2026-12-11):** the observer reads the logs (option b) and also takes the 13d sampler and its
history store; Download gives the whole masked log, bounded (10 000 lines or 5 MiB), whatever the filter shows; debug
lines are dropped and any `LogVerbosity` stays allowed; `_` counts as part of a name in the masking. **Decided by the
coordinator (open to the user):** only members of `pai` read the logs; a desktop user with `control` outside `pai` keeps
BLs's one failure line.

### Always running, and the node's metrics (user, 2026-12-11): built (LV2 and LV3 83bb97c0, M1 5d94f2c7, M2 eab2dd36, M3b 55d6d4ca, M4 aae09710, M4e 9a404aca, M5 1543d5c3, M6 in 286dd3c9, M7 1528e692, M8 docs cb36e3ee)

The user's three requirements of 2026-12-11: (1) the observer always runs, started with the manager, no on-demand start
with an idle exit; (2) monitoring moves to the observer: it samples each GPU's live VRAM, the node's RAM and CPU load,
keeps the history (13d's sampler and store), and the node page reads these through the bff, not from the manager; the
manager keeps the engine probe (`--list-devices`), the instances' state, convergence and failure reasons, the node's
static facts and the models folder; (3) the bff has the observer and the manager as dependencies, written in the units.

#### (1) The observer always runs

| Option | Units | Costs and risks |
| --- | --- | --- |
| **O1. Socket kept, service enabled on its own** (taken) | the socket unchanged; the service gains `[Install] WantedBy=multi-user.target` and `Restart=always`; enabled and started by `-core` beside the manager | Keeps running through a manager stop or crash, so the manager's log stays readable and the history has no hole, the reason for (b). While the observer restarts, connections wait in the socket's queue (`FlushPending=` defaults to no, systemd.socket(5)) |
| O2. O1 plus `PartOf=private-ai-manager.service` | tied to the manager | A stop or restart of the manager propagates to the observer (systemd.unit(5)); the administrator loses the manager log and the samples for that time; a crash is not propagated anyway, so the tie is partial |
| O3. No socket unit, the observer binds its own | one unit | The observer cannot give the socket the group `private-ai-bff` (an unprivileged owner may change a file's group only "to any group of which that owner is a member", chown(2), https://man7.org/linux/man-pages/man2/chown.2.html), and a bind race at boot comes back. Rejected |

The service still takes its socket from systemd when started directly ("all socket file descriptors whose unit shares the
same name as the service are passed to the spawned process", systemd.service(5) `Sockets=`,
https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html), ordered after its socket.

**The units.** `private-ai-observer.service`: `Restart=always` (100 ms default `RestartSec=`, systemd's default start limit
catching a crash loop: an observer started at euid 0 refuses five times, then stays failed), `[Install]
WantedBy=multi-user.target`, `StateDirectory=private-ai-observer` (0700, the history store); no device, group or network
added for the metrics. `private-ai-bff.service`: `Wants=private-ai-manager.service private-ai-observer.service` and
`After=private-ai-manager.service private-ai-observer.socket`.

**The bff's dependencies: `Wants=` and `After=`, not `Requires=`.** With `Requires=`, a dependency that fails to start
keeps the bff from starting (no sign-in page, no message), and every `-core` upgrade and every `systemctl restart
private-ai-manager` stops or restarts the bff, ending every web session (they live in its memory) and every log stream
(systemd.unit(5)). The bff already answers well without either: sign-in 503 `session-unavailable`, the log routes 503
`log-unavailable`, the metrics routes 503 `metrics-unavailable`. `After=` gives the boot order and, reversed, the stop
order (the bff's streams end before their source). A bff whose observer is down serves everything else; the node page's
memory falls back to the engine rows of `/api/node/devices` labelled with `probedAt`. A failed observer whose socket still
listens makes a connect wait: the bff's bound answers (10 s for a log, 2 s for a live metrics read).

**Packages (`-core`).** Boot: `sockets.target` brings the socket up early; `multi-user.target` starts the manager, the
observer and the bff, the bff after the other two. A `-core` upgrade stops and restarts the manager, the socket and the
observer, the bff answering 503 meanwhile; dpkg configures `-core` before `-bff` (same-version dependency). deb postinst:
the service joins the socket's `was-enabled` / `enable` / `update-state` block, restarted on an upgrade, started on a first
install; postrm purge removes the units' state, the history store kept. rpm `%post` enables the socket and the service on
the first install **and on an upgrade** unless `systemctl is-enabled` answers `masked` (an administrator who wants the
observer off masks it; `disable` alone is undone at the next upgrade; preference over a marker file); `%posttrans`
restarts the service when enabled; `%preun` `disable --now`. `-bff`: no script, the units carry the dependency.

#### (2) The sampling

- **What, and from where** (world-readable, no device and no group needed): each GPU's VRAM, for every display-class PCI
  device bound to `amdgpu`, from `mem_info_vram_total` and `mem_info_vram_used` under `/sys/bus/pci/devices/<bdf>/`
  (0444; kernel docs, amdgpu "GPU Memory Usage Information", https://docs.kernel.org/gpu/amdgpu/driver-misc.html), with
  `host::vram` (64-byte cap, floored to MiB, `memory-read-failed` when missing, not a number or used above total), any
  other driver `memory-no-source`; the device list walked at every sample (a rebound card shows within a second), at most
  `MAX_GPU_ROWS`. RAM: `/proc/meminfo` `MemTotal` and `MemAvailable`, used = total minus available (proc_meminfo(5),
  https://man7.org/linux/man-pages/man5/proc_meminfo.5.html). CPU load: the aggregate `cpu` line of `/proc/stat`, busy =
  1 minus (idle + iowait) over total, from two reads one interval apart, in per mille (proc_stat(5),
  https://man7.org/linux/man-pages/man5/proc_stat.5.html). Each failing source gives its reason key for that sample, never
  fails the sample. The readers live in `pai-core` `node_sample` beside `host`, taking a root a test points at a fixture
  tree; not 13d's planned `pai-hwmon` crate (preference: three small readers need no crate, and the manager cannot link
  `pai-app`'s `hwmon`; 13d's further series, GPU busy, GTT, memory activity, swap, disk, NVML, join the same module when
  asked).
- **Cadence: one sample a second**, on the observer's own thread, independent of connections, its period kept by a
  deadline, not a sleep after the work.
- **The clock.** The period is kept on `Instant` (`CLOCK_MONOTONIC`, https://doc.rust-lang.org/std/time/struct.Instant.html;
  "not affected by discontinuous jumps in the system time", clock_gettime(2),
  https://man7.org/linux/man-pages/man2/clock_gettime.2.html). Each sample is stamped with the wall clock (`SystemTime`
  whole seconds since the epoch), the `time_s` handed to `History::add` and the Live sample's `time`: the page labels in
  wall time and the store outlives reboots. **No guard**: the latest wall clock wins, and `History` judges every slot by
  its `start`, so a step back by d misdates or loses up to d of history and nothing stops; a step forward leaves the
  skipped buckets as gaps; a stamp before the epoch is not folded (the Live sample still updates). Rejected: (a) a guard
  skipping any stamp older than the newest written, which stops the history for as long as a clock that ran ahead (a bad
  RTC) was wrong, days or years; (b) `CLOCK_BOOTTIME` plus the wall time read at start, which carries the start's error
  into every label (the observer starts before a clock sync) and needs a re-anchoring rule per reboot. CPU load depends on
  neither clock.
- **Live**: the newest sample only, in memory. 13d's 15 min ring served an SSE catch-up this design does not have (the page
  polls), so it is not built.
- **History: 13d's tiers** (5 s for 1 h, 20 s for 4 h, 2 min for 24 h, 15 min for 7 days, 1 h for 30 days; min, average,
  max and count per bucket, count 0 a gap), fixed in code: 13d's `[Metrics] Tiers` key waits. Series `cpu`, `ram` and one
  `vram:<pci>` per card with a reading, at most 2 + `MAX_GPU_ROWS` (32). A series holds 3 552 slots of 40 bytes, 142 080
  bytes; at 34 series about 4.6 MiB, under 2 % of `MemoryMax=256M`.
- **Where: in memory, and SQLite in the observer's `StateDirectory`** (`/var/lib/private-ai-observer/metrics.db`, 0700,
  owned by `private-ai-observer`; `ProtectSystem=strict` leaves a `StateDirectory=` writable, systemd.exec(5)), as the user
  decided for 13d on 2026-11-21: one table `buckets` keyed by (series, tier, slot) `WITHOUT ROWID`, overwritten in place,
  one commit a minute; `rusqlite` `bundled`, a Linux-only dependency of `pai-manager`. One connection held across commits,
  reopened after a failed write, a set-aside, or when the file at the path is not the one it opened (`(dev, ino)`);
  `PRAGMA quick_check` once per open; `busy_timeout` 250 ms; 1024-byte pages for a new store; `journal_size_limit` 1 MiB
  (`crates/manager/src/observer/store.rs`).
- **Across a restart**: the tiers come back from the store (buckets past their tier's retention dropped, and any whose
  start is after the restore's wall time, "The clock"); the live sample is empty until the first second; the time the
  observer was down reads as gaps. Up to a minute of folded data is lost at each stop (no commit at `SIGTERM`: preference,
  one less path). A store that cannot be opened or written leaves the live sample and the in-memory tiers running, the
  failure logged.
- **Account and rights.** The unit hides `/dev` (`PrivateDevices=yes`), not `/sys` or `/proc`, and `/proc/meminfo` and
  `/proc/stat` are the host's, not the network namespace's. No new group, device or capability; NVML would need
  `/dev/nvidia*` (`DeviceAllow=`), not designed now.

#### (3) The wire

Two requests on the observer's socket, the same framing, peer check and principal rule (a current `pai` member, else
`{"error": "not-authorized"}`), one request per connection:

- `{"Live": {"principal": "<user>"}}` answers one frame `{"sample": <the newest sample> | null, "done": true}` (`null` before
  the first sample). A sample: `{"time": <wall seconds since the epoch, integer>, "gpus": [{"pci": "0000:03:00.0",
  "total_mib": n, "used_mib": n} or {"pci": "...", "reason": "<key>"}], "ram": {"total_mib": n, "used_mib": n} or
  {"reason": "<key>"}, "cpu": {"busy_permille": n} or {"reason": "<key>"}}`, the cards in bus order, the keys
  `memory-no-source`, `memory-read-failed`, `ram-read-failed`, `cpu-read-failed`, `cpu-no-baseline`.
- `{"History": {"principal", "range"}}`, `range` one of `"1h"`, `"4h"`, `"24h"`, `"7d"`, `"30d"` (the tiers' retentions; no
  free `from`/`to`, so no reply is larger than one tier), answers frames `{"step": <s>, "series": [{"name", "buckets":
  [[start, min, avg, max, count], ..]}]}` of at most 1 MiB each, the last with `"done": true`. Each series is whole in one
  frame, in name order; buckets oldest first, count 0 a gap; `avg` a number, the others integers.
- A refusal: `{"error": "metrics-bad-request"}` for a `Live` or `History` body whose arguments do not parse; a body with
  none of the four tags keeps `log-bad-request`.

No cursor and no stream: the page polls the newest sample (user, 2026-12-11); a 1 s stream can be added later as a third
request without changing these two.

**The bff** (`crates/bff/src/metrics.rs`), behind the session and the `Host` guard:

| Route | Session | Answer |
| --- | --- | --- |
| `GET /api/node/metrics` | `peeked` (polled, `fe/DESIGN.md` section 6) | `{readAt, gpus: [{pci, totalMib, usedMib} or {pci, reason}], ram: {totalMib, usedMib} or null, ramReason, cpu: {busyPermille} or null, cpuReason}`, `readAt` UTC text or `null` before the first sample; the page names a card by joining `pci` with `/api/node`'s rows |
| `GET /api/node/metrics/history?range=<r>` | `current` (choosing a range is the user's act) | `{range, step, series: [{name, points: [{t, min, avg, max} or null]}]}`, a `null` point a gap; 400 `metrics-bad-range` for another `range` |

Failures as the log routes: 503 `metrics-unavailable` when the connect fails or no `done` frame came within the bound
(2 s for `Live`, 10 s for `History`); 403 `session-not-administrator` ending the session on `not-authorized`; 502
`client-other` otherwise, a close before `done` included. `metrics-bad-range` is answered before the observer is connected: no
`range`, two of them, or a value that is none of the five. Both keys are raw wire keys of `metrics.rs`, in neither `checks.rs`'s list nor
a strings file under their own name: the node page words the first as `node-usage-unavailable` and treats the second as any
failed read (`fe/src/node.ts`).

**What changes on the existing routes and the manager.** The manager's node read carries no reading since M7 (1528e692): `GET /api/node` has no `memory`, `memoryReason` or
`memoryReadAt`; `NodeInfo`'s D-Bus signature is `(s name, s version, s kernel, s vulkan, a(sssssbss) gpus)` and the pipe has
no memory fields (PROTOCOL 12). `GET /api/node/devices` is unchanged: the probe's `freeMib` is a placement fact, `ramMib`
and `cpuThreads` the node's static inventory.

#### Windows

No observer on Windows. As LM decided (user, 2026-12-09), no live value there: `/api/node/metrics` and its history answer
503 `metrics-unavailable` under `cfg(windows)` without connecting, and the page shows the engine rows labelled with
`probedAt` and no RAM or CPU figure. A Windows sampler (PDH and D3DKMT for VRAM, as `pai-app`'s `hwmon` reads them) waits
for a real Windows node, in a Windows observer service designed then.

#### Trust boundaries (additions to the table above)

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| bff to observer, metrics | as for logs | as the bff: read the node's VRAM, RAM and CPU figures and their history, which any `pai` member sees on the node page | peer closed; `not-authorized`; 16 connections |
| Observer to sysfs, `/proc`, its store | world-readable files; its own 0700 directory | a compromised observer can report false figures and fill its own directory; still no network, no device, no write elsewhere | a failed read is a reason for that source; a failed store leaves the live sample |
| systemd to the bff (`Wants=`) | the units | nothing new | a missing manager or observer leaves the bff serving, each route 503 |

#### Decided by the user (2026-12-11): every recommendation taken

The observer is its own enabled service that stays up when the manager stops (not tied by `PartOf=`); the bff has
`Wants=` + `After=` on both (not `Requires=`, which ends the web sessions at every manager restart); the node page polls
the newest sample (not a 1 s SSE stream now); the history is SQLite in the observer's state directory (not memory only);
VRAM, RAM and CPU load are sampled now (13d's whole set later).

## Copy another model entry's settings when adding a model (`PLAN.md` step 17, user 2026-12-14): built (S17a fa4df611, S17b b362bd65, S17c dd6f498f, S17d f9110779, S17e a55e4909; 2026-12-14)

An administrator adding a model to an instance profile can start the new entry from another existing model entry's
settings instead of the defaults. The created entry carries exactly the source's setting keys and values; a key that does
not fit this node is refused as any save would be; the same copy is a `pai` flag for headless nodes and scripts. The
settled choices (user, 2026-12-14): add time only; the whole entry, never a subset; the source any entry of THIS node
until step 14's hub mode; the same copy as a `pai` command or flag; the written entry judged like any save, the answer
carrying `{running, notConverged}`.

### Where the copy happens: a manager verb, not the client reading and writing

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. A manager verb does the copy**: `AddInstanceProfileModelFrom(profile, model, fromProfile, fromModel)` reads the source entry's keys under the `writing` lock, runs the entry save's checks on them, and writes the target entry in ONE write | One new verb on both transports, PROTOCOL 13, the client method and the `pai-app` `Backend` passthrough | A refused copy writes nothing; one write, one render, one affected answer; the logic lives once in the manager | **Taken** |
| B. The client reads the source and writes the target through the existing verbs (an empty add, then a save) | No new verb | TWO writes and renders, an empty entry in between (a running instance serves the model with default placement until the second write), the copy logic duplicated in the bff AND `pai`, a crash between the writes leaves the empty entry | Rejected |

A new method name fails closed where an optional field would not: an older manager answers `BadRequest` for a method it
does not know, instead of silently dropping a `from` and writing an empty entry.

`add_instance_profile_model_from` (service.rs, beside `add_instance_profile_model`), gated `Action::Tune` with its `As`
form, answers in this order, each before a byte is written:

1. the target profile the pool has no section for: `NoInstanceProfile(profile)`, as the add's;
2. the target model profile `models.ini` has no section for: `no-model-profile-named` `[model]`, as the add's;
3. the target profile lists the model already: `instance-profile-model-listed` `[profile, model]`, as the add's;
4. the source profile the pool has no section for: `NoInstanceProfile(from_profile)`;
5. the source profile does not list the source model: `no-instance-profile-model` `[from_profile, from_model]`;
6. the source entry's keys fail the save's `check_entry_values`: the save's own keyed refusal;
7. the source's `device` lies outside the TARGET profile's server profile `Devices` (`check_entry_device_bound`, the
   entry new so its device is NEW): `model-profile-device-outside`. This is the cross-node case: a source naming GPUs
   this node does not have is refused here.

Then the manager appends the target entry holding exactly the source's keys, in the source's order
(`pai_core::instance_profiles::set_entry_keys`), and writes the pool under the `writing` lock; the answer is the affected
answer, wired exactly like `AddInstanceProfileModel`. An empty source entry copies to an empty entry. The source's values
are read cut (`ini::section_keys`), so its inline comments do not ride.

**The sources** are the node's entries, from the existing pool reads (no new verb): the web's `GET
/api/profiles/instance` rows `{id, name, server, models: [...], usedBy}`, each (profile, model) pair named by its instance
profile and its model's name (else id); `pai instance-profile list` for the CLI.

**The CLI**: `pai instance-profile add <profile> <model> --from-profile <SOURCE> --from-model <SOURCE>`, the two flags
optional and required together (clap `requires`), each resolved by name or id. One flag pair on `add`, not a new
subcommand. The source is a pair, not one `<profile>/<model>` value, because an instance profile NAME may hold a `/`
(`check_name` refuses control characters, `;` and `#`, not `/`).

**The bff route**: `POST /api/profiles/instance/{id}/models` keeps its path and its 201 `{running, notConverged}`; its body
takes optional `fromProfile` and `fromModel`, both present a copy, both absent the plain add, exactly one present or a
non-string 400 `instance-profile-malformed` (the manager not asked). A source the pool has no section for (profile or
entry) is 422 marking the `from` field; a missing target keeps the plain add's 404 with no field, told apart on the name
the manager echoes (`NoInstanceProfile(p)` with `p` equal to the path `id` is check 1, since check 4 succeeds when
`from_profile == id`); every other failure maps as the create's `copy_failure` and `write_failure` do (session ended on
`NotAuthorized`, the entry save's check keys at their own status and `field`).

**The trust boundary**: the add's own `tune` gate (`org.privateai.manager.tune`: a member of `pai-automation` with no
password, a member of `pai` with its kept authorization; Windows: `pai`, `pai-automation` or LocalSystem) and `As` path
(`AddInstanceProfileModelFromAs`, answered only to the bff's account for a current member of `pai`). No new polkit action,
group or permission: a caller that can add can copy. An attacker on the browser side gains nothing the add did not allow:
the copy writes only through the manager's checks, and a source the node does not hold is refused, never read from
another node.

Within the settled choices this record decided, with no user decision needed: the copy is a manager verb (A); the
sources come from the existing pool read; the CLI form is a flag pair on `add`. The one line step 14 owes (its source
list reaching other nodes' entries) is at Part 2's decision 5.

## The instance profile copy carries the chosen model profiles (`PLAN.md` step 20 S20b, user 2026-12-14): built (S20b-1 297c8d09, S20b-2 c03080cf, S20b-3 f63aacae, S20b-4 bc6ef810, S20b-5 2ef145b8, S20b-6 1f13cc91; 2026-12-14 to 15); the hide flag built with S20a (ba79c7a4) and removed by the user's ruling of 2026-12-15 (S22 f13f10be)

An administrator creating an instance profile from an existing one chooses which of the source's model profiles the new
profile carries. The user's words (2026-12-14): "voglio creare un nuovo instance profile da uno già esistente voglio che
mi sia data la possibilità di selezionare il model profile selezionato nell'instance profile sorgente", then "Sì,
selection + flag", and "al massimo un flag nascondi model profile già in uso", the flag in both the add form (S20a) and
this one. The flag was built and then removed by the user's ruling of 2026-12-15 ("ripartire dallo stato precedente alle
modifiche fatte e devi permettere di selezionare nella lista model profile anche i model profile già in uso. rimuovi Hide
listed model profiles"; on which list the in-use model must be selectable: "Entrambe le liste"), landed in S22 f13f10be:
the add form's select offers every named model profile of the pool, the listed ones included, a duplicate add the
manager's 409 `instance-profile-model-listed` with the pre-S20a rendering; the create picker keeps its lead, checked list,
in-use marks, pick and carry errors, with no flag. The pains behind the request: editing an entry in place loses the
before state; a profile from scratch means reconfiguring every key; the A/B comparison runs through `bench run` per
profile. Before S20b the copy carried EVERY entry of the source with no choice; with no carry list it still does.

The copy verb it builds on: `CopyInstanceProfile(from, profile)` copies `[<from>]` and every `[<from>/<m>]` in order,
gated `configure`, with its `As` form; it renders nothing (no instance uses the new profile).

### (1) The carry choice: a multi-select of the source's entries, pre-checked, default all

A profile lists any number of entries, so the picker is a checkbox list of the source's entries, every one checked by
default; an untouched copy is the old copy. A single-select is rejected: one per copy would force N copies for N entries,
against the A/B pain. The wire carries the pick as a SET: the carried entries keep the SOURCE's file order whatever order
the caller listed, a repeated id collapses.

### (2) "già in uso" in this form: a model profile listed by an instance profile other than the source

The source's own listing is what makes each entry a candidate, so it never counts as "in use" (else every candidate is
in use and the form empties). The fact is the listing, not the run state: a stopped instance's model profile is still
listed (rejected reading: "served by a running instance", which would un-mark a model another profile lists while its
instance is stopped). Every candidate shows; the in-use ones are marked and linked to the profile row that uses them
(brief 83, 83.5, keeping 82.16). The mark is client-side and never a wire field: the fe computes it from the model list's
`usedBy` minus the source's id. The CLI's caller passes an explicit list, which is its filter.

### (3) The wire shape

- bff: `POST /api/profiles/instance` takes `carry`, an optional array of model profile ids, only with `from`. Absent is the
  old copy; present, the handler calls the carrying method of the body's form (the named body, the web's:
  `create_instance_profile_named_carrying`; the explicit-id body: `copy_instance_profile_carrying`). An empty array, a
  non-array, a non-string element, or `carry` without `from` is 400 `instance-profile-malformed`, the manager not asked.
- The manager: `CopyInstanceProfileCarrying` and `CreateInstanceProfileNamedCarrying(name, server_profile, from, carry)`,
  each with its `As` form, PROTOCOL 14; the client method of the create answers the drawn id; `pai-app` `Backend`
  passthroughs. A carry list takes the Copy branch even when `from` is empty, so check 2 refuses it there
  (`NoInstanceProfile`) and a direct caller never gets a fresh profile that silently dropped the list.
- No client-side protocol gate (decided 2026-12-14 at the reviewer's escalation): an old manager refuses loudly at the verb
  call (the pipe's `BadRequest`, the bus's `UnknownMethod`); a check inside `version()` guards nothing the verb call does
  not, since `version()` has no production caller and a client may never call it.
- CLI: `pai instance-profile create <p> --from <q>` takes a repeatable `--model-profile <MODEL>` (clap `requires` `--from`),
  each resolved by name or id; zero occurrences is the old copy.
- Copy semantics, kept: the carried sections byte for byte, the source's order, the name dropped, `[<from>]`'s server
  profile reference copied, the source untouched. No entry is re-checked: the keys are judged when the profile is applied
  or an entry saved.

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. New carrying verbs beside the copy and the named create**, PROTOCOL 14 | One method each on both transports, the client, the passthrough | An older manager answers an unknown method, loud on both transports; the existing verbs never move | **Taken** (the S17 rule: a new method name fails closed where an optional field would not) |
| B. The carry list as an extra parameter of the existing verbs | No new method | On the Windows pipe an older manager ignores the field and copies EVERY entry where the caller picked a subset, silently; on D-Bus the signature change breaks an older client | Rejected |

### (4) The refusals and races

In order, each before a byte is written:

1. The target's id and existence, as the create answers them.
2. The source the pool has no section for: `NoInstanceProfile(from)`, 422 field `from`.
3. An empty carry list: the bff 400s before the call; the verb refuses a direct caller's empty list with
   `instance-profile-empty-carry` (a copy carrying nothing is a plain create, and one shape keeps one meaning).
4. A carry id the source does not list: `no-instance-profile-model` `[from, model]`, 422 marking the `carry` field.
5. The race: the copy holds the `writing` lock once and matches the carry list against the source it reads UNDER that
   lock, so an entry deleted after the caller's picker read answers check 4; nothing is written.

### (5) The trust boundary: `configure`, as the copy

No new permission, group or polkit action: the carrying copy is the copy's gate, `configure` (a `pai` member; Windows:
`pai`, `pai-automation` or LocalSystem), its `As` form answering only to the bff's account for a current member of `pai`,
a refusal ending the session. On the browser side the carry list only narrows the copy: it adds no entry the source lacks
(check 4), cannot touch the source, renders nothing. Every refusal writes nothing (one lock hold, one write); an older
manager meets an unknown method. The one window: a new client against an OLD manager on the Windows pipe needs a broken
install (the packages pin every framework package to `-core` at one version), and option A answers it loudly.

### (6) No bench change, no migration

The A/B is two instance profiles and a `bench run` per profile, which `bench run`'s `--model-profile` and instance profile
flags already serve. `instance-profiles.ini` keeps its shape: the carry list is a call parameter, never a file field.

### The settled choices, and what this record adds

The user settled (2026-12-14): the selection, the flag, the flag in both forms, the default under S20a's rule. The flag
half is superseded by the ruling of 2026-12-15 (S22 f13f10be): no flag in either form, the listed ones selectable in both
lists. Within the settled words this record decided: the multi-select with default all (1); "in use" as listed by another
instance profile, a client-side mark (2); the new carrying verbs, PROTOCOL 14, and no client-side protocol gate (3); the
five checks and the locked-read race (4); `configure`, no new permission (5). If "già in uso" meant "served by a running
instance" rather than "listed by another profile", the mark's data source would change (the instances' running state);
the 2026-12-15 ruling leaves the listing reading untouched (the marks stay, only the flag goes).

## Shadows: a model profile is a template, each instance profile entry is a Shadow of it (user, 2026-12-15): built (afe791fd, 2026-12-16; all five slices in one commit; the start's guard after a failed step, 3454f411); the rename of a Shadow (user, 2026-12-16) built (34a 789b6612, 34b 9b13ab90, 34c f6a39c00); switching a Shadow off (user, 2026-12-16) built (35a to 35d, PROTOCOL 16)

This record REPLACES the earlier "Variants" design of the same day (the `[<p>/<m>#<v>]` key, `AddInstanceProfileVariant`, the
default entry that stayed `[<p>/<m>]`). The user's second ruling (2026-12-15), not to reopen: a model profile holds the
model's own settings (sampling, chat, speculation, source) exactly once and is a template, NO instance serves it directly;
every time one is added to an instance profile a **Shadow** is created, with a name the user types at creation (what a
client sees and selects; locked afterwards in this ruling, renamable since the user's ruling of 2026-12-16, "Renaming a
Shadow" below, while its link to the original stays fixed) and no model settings of its own; the render takes every model key from
the original and the hardware keys (placement and memory) from the Shadow's entry; Shadows are not in the model profile list
and not editable as model profiles, they are rows of the instance profile page ("Shadow of <original>") whose entry page edits
the hardware keys as today; one original may have several Shadows in one instance profile (`Qwen4`, `Qwen4_v2`), each with its
own hardware, all served; deleting the original is REFUSED while any Shadow of it exists in any instance profile (user, 2026-12-15, replacing
a delete cascade: the user first removes each entry that cites it); removing a Shadow from an instance profile deletes it.

### What existed before the build (read in the code at design time, line numbers of then)

- An entry is `[<p>/<m>]` in `instance-profiles.ini`, unique per pair: `instance_profiles::parse` joins a repeated model
  (`crates/core/src/instance_profiles.rs:42-105`), `add_instance_profile_model` refuses a second with
  `instance-profile-model-listed` (`crates/manager/src/manager/service.rs:4485-4516`). The entry's keys are the hardware half
  (`checks::PLACEMENT_KEYS`, `crates/core/src/checks.rs:546`); `check_entry_values` refuses any other key with
  `model-profile-stay-key` (`service.rs:8849-8862`).
- The render walks the POOL's ids in the pool's order and, for each id that has an entry, writes the model profile's section
  under its served name (`display-name`, else the id) with the entry's keys over it, the name keys left out
  (`pai_core::assign::render_profile`, `crates/core/src/assign.rs:253-299`; `served_name`, `assign.rs:318`). The engine never
  sees an id. A pool id with no entry renders nothing (`assign.rs:263-265`), and an entry naming no pool section too
  (`assign.rs:266-268`).
- The gateway maps each section of an instance's render back to a model profile through the POOL's served names
  (`served_profiles`, `crates/manager/src/manager/gateway.rs:264-278`, used by `gateway_models`, `gateway.rs:283-296`).
- Deleting a model profile is refused while any instance profile lists it (`model-profile-assigned`, `service.rs:3333-3380`,
  `entry_profile_owners`, `service.rs:8598`). `set_entry_keys` rewrites the whole entry from the key list it is given
  (`instance_profiles.rs:171-180`). PROTOCOL is 14 (`crates/manager/src/manager/pipe.rs:90`).

### Options: where a Shadow lives

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| A. A hidden section `[<id>]` in `models.ini` with `same-as = <original>` and `display-name`, plus the entry `[<p>/<id>]` | Two files per create, delete and copy (models.ini, then instance-profiles.ini), a crash between leaves an orphan | EVERY reader of `models.ini` must learn to skip it: the model profile list, tags and their prune, `model-profile-no-model` (`checks.rs:1534`, a Shadow has no `model`), bench, the import, the gateway, `pai model` listing, the re-key. One missed reader shows a Shadow as an editable profile or refuses the file | Rejected |
| **B. The Shadow IS the entry: `[<p>/<s>]` in `instance-profiles.ini`, holding `same-as = <original id>`, `display-name = <name>` and the hardware keys** | One file, one write, one lock hold; no reader of `models.ini` changes (the pool holds originals only, so "hidden and not editable as a model profile" is true by construction) | The readers of ENTRIES that treat the entry id as a pool id change (the render, the owners, the gateway map, bench's entry lookup); an older manager reads `[p/<s>]` as a model the pool lacks and renders nothing for it (fails closed, never another entry's hardware) | **Taken** |
| C. Shadows in a third file | A new file, a new record | Another file to migrate, back up, copy and keep in step | Rejected |

B is "the design's equivalent" the user allowed for a hidden model profile `same-as`: the Shadow is a model id, namely the
`<s>` of its entry, so every route keyed by a model id stays keyed by one.

### Design (B)

**Keys and ids.** The Shadow is its entry `[<p>/<s>]`: the reserved keys `same-as` and `display-name`,
then the hardware keys; its id, what each draw skips and the render's rules are the data model's
([DATA-MODEL.md](DATA-MODEL.md#ids-and-names), [2.2](DATA-MODEL.md#22-file-format-rules)). The
decisions: the id is **unique on the node** (user, 2026-12-15, replacing a per-profile draw), meaning no
Shadow id equals a model profile id, an instance profile id or another Shadow's, so a log line or
refusal naming `<s>` names one thing and a later move of entries between profiles needs no rename; the
model and instance profile draws skip every Shadow id too. An entry is still addressed by the pair
`(p, s)`. Every path that writes an entry into another instance profile (today the copy branch of
`write_new_instance_profile`, reached from the two copy verbs and a create with a `from`) draws a FRESH
`<s>` and keeps its `same-as`, `display-name` and hardware keys; the carry list keeps naming the
SOURCE's Shadow ids. `same-as` is not a placement key, so an entry save refuses it
(`model-profile-stay-key`): the original cannot be re-pointed. `display-name` was refused the same way
(the name locked, user 2026-12-15) until the user's ruling of 2026-12-16: the entry save now takes it,
judged by the name rules ("Renaming a Shadow" below). The entry writers keep the two lines first when
they rewrite the keys (`set_entry_keys`).

**Name rules.** The name is judged at creation and, since 2026-12-16, at a rename (against the profile's
OTHER entries: "Renaming a Shadow" below): the model id charset (`checks::model_profile_id`, letters, digits, `.-_`,
`checks.rs:749`, what a client may type; refusal `invalid-model-profile-id`, an empty name included), and unique, ignoring
case, among the names THIS instance profile already answers to (`profile_ids::check_names_unique`, key `profile-name-taken`):
as built, the `display-name` of every entry, every entry id and every original (`same-as`) the profile holds
(`profile_shadow_names`, `crates/manager/src/manager/service.rs:11486`, build decision 2026-12-16), so a name never collides
with an argument the entry resolution below also accepts. One instance profile is rendered by every instance that runs it, so
uniqueness per instance profile is exactly uniqueness within one render, which is the only place a collision matters to
llama-server (two `[name]` sections in one `models@<id>.ini`). Across instance profiles a name may repeat: two instances already
serve a model under one name today, and the gateway already folds equal names from several engines (the same rule as now). No
node-wide rule, so the migration below never has to rename. The original's own `display-name` is no longer a served name: it
is the template's label in the model profile list, and the three node-wide name checks on a model profile
(`service.rs:3187`, `3944`, `4082`) keep judging it as a label, unchanged.

**The render**: the rule is [DATA-MODEL.md](DATA-MODEL.md#22-file-format-rules), "The render". The
decision behind its order (the pool's ids, then the entry file's): a profile of one Shadow per model
renders byte for byte what it rendered before Shadows, so the `launch@<id>.ini` digest does not move
and no running instance drifts at the upgrade. `same-as` joins the left-out name keys, since the engine
refuses an unknown key; an entry with no `same-as` serves nothing, whatever the pool holds under that id.

**Resolving a Shadow, one place.** `pai_core::instance_profiles` gains `Entry.same_as: Option<String>` and `Entry.name:
Option<String>` read by `parse`, and one function `shadows_of(profiles_text, original) -> Vec<(profile, id)>`; the manager's
delete refusal is built on the same reading (`shadows_of_model` and `shadow_holders`, `service.rs:11516`, `:9933`).
**An entry argument** (build decision 2026-12-16) resolves by one function, `instance_profiles::resolve_entry`
(`crates/core/src/instance_profiles.rs:80`): first an entry id of the profile (the Shadow id, any letter case); else every
entry whose `display-name` or whose `same-as` equals the argument, taken together; one hit is that entry, several are the
keyed refusal `instance-profile-model-several` (args: the Shadow ids, file order; 409 in the bff), none is
`no-instance-profile-model`. Where it runs: in the manager for `RemoveInstanceProfileModel` and for the add's source entry
(`service.rs:5210`, `:5132`); in the bff for the entry page and its save (`entry_id_of`, `crates/bff/src/instance_pool.rs:517`,
the save then calls the manager with the resolved id); in `pai` for remove and placement (`crates/cli/src/cli.rs:3252`,
`:3299`); in bench (`crates/app/src/bench/sweep.rs:1351`). `SetInstanceProfileModel` and the copy's carry list take exact
entry ids in the manager (`service.rs:4706`, `:4115`), so a client that sends a name there gets
`no-instance-profile-model`, never another entry's write. The gateway's map (`served_profiles`, `gateway.rs:264`) is built
from the instance profile's entries (served name to `same-as`) instead of the pool's names, since a Shadow's name is in no pool
section; a render section with no such entry is dropped as today.

**Migration of today's entries** (new step in `Manager::start_up`, `service.rs:6264`, after `migrate_model` and the M8
re-key so `same-as` takes final ids, before the render pass; under `writing`; one read and one write of
`instance-profiles.ini`, so a crash leaves the old file or the new one). For every entry `[<p>/<m>]` with no `same-as`:
if `m` is a pool section, the section becomes `[<p>/<s>]` with a drawn `<s>` free on the node (the rule above: no id of
`instance-profiles.ini` nor of `models.ini`, nor one drawn earlier in the same pass), the lines `same-as = <m>` and
`display-name = <served_name(pool, m) or m>` first, the hardware keys after, in order; if `m` is no pool section the entry is
dropped (it rendered nothing: pruned). The served name is the one the render writes today (the model's own name, the first name of the prefill order, so no suffix is ever added), so a client sees the SAME names
before and after, and the whole render is byte identical (above). A model listed by two instance profiles gets two Shadows,
the same name in both profiles: safe (above), and each keeps its own hardware as it has. Idempotent: after the pass every entry
has `same-as`, so a second run finds nothing and writes nothing; an entry an older client adds later (no `same-as`) is converted
at the next start. The same pass prunes the Shadows whose `same-as` names no pool section (a hand edit of the file). What the user feels: the entry page URL changes (its id is the Shadow's, not the model's), and a later rename of the
model profile no longer renames what clients select (the Shadow's name is its own; it was locked by the
user's rule of 2026-12-15, and since 2026-12-16 it is renamed on the Shadow's entry, never through the model profile).

**What Duplicate becomes.** The entry menu's Duplicate (brief 85, `create_model_profile` with `from` followed by an add;
`instance-profile-duplicate-*`, `fe/src/strings/en_US.json:138-149`) is replaced by **Add another Shadow**: the same name
dialog, then `AddInstanceProfileShadow` with this entry as the hardware source; it makes no model profile, so a change to the
original reaches it (the user's rule), and what it cannot do (a different sampling) is done as before from the MODEL PROFILE
page's own Duplicate (S17), which makes an independent template. Existing Duplicate copies stay independent model profiles and
are NOT converted. The add form's "start from another entry" (brief 81, `add_instance_profile_model_from`, `service.rs:4544`) is
the same verb's `from`. Briefs 82 and 84 (the listed-model marks, the 409) lose their reason: a model may be added any number of
times, so the picker never hides or marks a listed model and `instance-profile-model-listed` is gone.

**Verbs and protocol (PROTOCOL 14 to 15).** New, with `As` forms, the right `tune` (`Action::Tune`), pipe and D-Bus, client trait
and `pai-app`'s `Backend`: `AddInstanceProfileShadow(profile, original, name, fromProfile, fromEntry)` (both `from` strings empty
for none; under `writing`: the profile, the original in the pool (`no-model-profile-named`), the name rules, the source entry
of the given profile (`no-instance-profile-model`), `check_entry_values` and `check_entry_device_bound` on the source keys as
`add_instance_profile_model_from` judges them, then one write) answering the Shadow id with the affected answer (`running`
and `notConverged`, D-Bus `(s, AffectedAnswer)`, `crates/manager/src/manager/dbus.rs:1947`). As built (2026-12-16) a
source entry given without its profile is the keyed `instance-profile-source-missing` (`service.rs:4519`), and the source
entry is named as `resolve_entry` names one. REMOVED: `AddInstanceProfileModel` and `AddInstanceProfileModelFrom`; an older client meets an unknown method, loud on both
transports (the S17 rule: a new name fails closed where an optional field would not). UNCHANGED: `RemoveInstanceProfileModel`
(removing the entry IS deleting the Shadow), `SetInstanceProfileModel` and the instance profile copy verbs, their model argument now
the Shadow id; a copy carries each Shadow under a freshly drawn id with its keys whole, so the copy has the same names (a
different profile), and its answer is unchanged (`()`, or the new profile's id), the new Shadow ids read from the profile like any entry. The pipe parser ignores
unknown fields, so the bump is for the record: local skew needs a broken install (playbook).

**Deleting the original.** No cascade (user, 2026-12-15). `delete_model_profile` (`service.rs:3333`) keeps its refusal
`model-profile-assigned`, now judged on Shadows: `entry_profile_owners` (`service.rs:8598`, rebuilt on `shadows_of`) lists the
instance profiles holding an entry whose `same-as` is the id, and any one refuses the delete with `args` naming them; nothing
is written. As built the args are `[<model profile label>, "<holder>, <holder>"]`, each holder
`<instance profile label> (<Shadow name>)` in the pool's order, the label alone for a hand-edited Shadow with no name
(`shadow_holders`, `service.rs:9933`, used at `:3643`). To delete the original the user first removes every Shadow, that is removes each
entry that cites it from its instance profile (`RemoveInstanceProfileModel`, unchanged: removing the entry IS deleting the Shadow,
no second step, no orphan); once the last is gone the delete is allowed and removes the pool section only, one write. A running
instance does not matter to the delete (the Shadows are gone by then; removing an entry while its instance runs is allowed today and
answers the running list). The delete with files (`DeleteModelProfileWithFilesAs`) has the same refusal and deletes no file when it
refuses. `GET /api/profiles/model/{id}/document` (the profile's read since NB8c) carries
`shadows: [{profile, profileName, id, name, enabled, engine}]`, `[]` when the model has no Shadow
(`crates/bff/src/model_document.rs` `document`), so the page can say why delete is refused and
link to each instance profile; no confirmation lists running instances.

**The bff.** The routes stay keyed by a model id, which for an entry is the Shadow's: `GET|PUT|DELETE
/api/profiles/instance/{p}/models/{m}` (`crates/bff/src/instance_pool.rs:260`) unchanged in path, `{m}` the Shadow id (or
any argument `resolve_entry` takes, above). As built (2026-12-16, read again 2026-12-18): `POST .../{p}/models` takes
`{model, name?, fromProfile?, fromModel?}` (`model` the original; the source pair both or neither, a one-sided or
non-string one 400 `instance-profile-malformed`, as is a `name` that is not a string; `add_model`,
`crates/bff/src/instance_pool.rs:852`) and answers 201 `{id, name, running, notConverged}` (`id` the Shadow's id, `name`
the name it took), plus `enabled` since 98d.B1 (a Strata configuration added while another is on arrives off; always
`true` for llama.cpp). A missing `name` is NOT 400: it defaults to the original's served name with
every character outside the model id charset replaced by `-` (`instance_profiles::default_shadow_name_of` and
`default_shadow_name`, `crates/core/src/instance_profiles.rs:149`, `:133`), then the first free of `<base>`, `<base>_cp01`
to `<base>_cp99`, found by retrying the add on `profile-name-taken` (`pai_core::client::add_shadow_first_free`,
`crates/core/src/client.rs:1844`): each try is one judged manager write, so a race is still decided by the manager. A
present but blank name is the manager's 422. The entry page and the rows of `GET .../instance/{p}` gain `name` and
`shadowOf: {id, name}` (`shadow_fields`, `instance_pool.rs:530`), `shadowOf.name` the ORIGINAL's served name (its
`display-name`, else its id: `profile_ids::display_name` through the manager's `ProfileNames`), read on the same connect
(`put_original_name`, `:553`; `null` when that read gave no answer) (additive; the fe's guards ignore extras). `GET /api/profiles/instance` row `models` stays a list of ORIGINAL ids, each once
(additive consumers keep their meaning). Keyed refusals on the existing `{key, args}` shape: `profile-name-taken` (409, field
`name`), `invalid-model-profile-id` (422, field `name`), `no-model-profile-named` (404), `no-instance-profile-model`,
`instance-profile-model-several` (409, args the Shadow ids). The model profile routes, list and tags do not change: no Shadow
is in `models.ini`.

**The web UI** (designer's brief first). The add form asks for the Shadow's name (prefilled with the first free name in this order,
user 2026-12-15: the model profile's own name, then `<name>_cp01`, `<name>_cp02`, and so on; "free" means not the `display-name` of
an entry of THIS instance profile, ignoring case, the same test the manager's `profile-name-taken` applies, and it does NOT look at
the node: other instance profiles and model profile names are not consulted; the user may overtype it, the manager judges the
result; no other automatic suffix anywhere; the charset hint is Duplicate's); "Add another Shadow" uses the same order. The WEB UI computes the suggestion from the rows it already holds (`GET .../instance/{p}` gives every entry's `name`), so no bff route or manager verb is added; the manager only enforces uniqueness and charset at the add (`profile-name-taken`), so a stale suggestion that lost a race is a keyed 409 shown on the name field, never a silent rename, the instance profile page lists Shadows as rows
with their name and a "Shadow of <original>" line, the entry menu's Duplicate becomes "Add another Shadow", the entry page shows
the name read-only (editable since 2026-12-16, "Renaming a Shadow") and edits the hardware keys as today, the model profile list is untouched, the model profile page, from `shadows`, disables Delete (or shows the keyed refusal)
and says which instance profiles hold Shadows of it, each a link, so the user removes them there first. `pai` takes the Shadow id where it takes an entry and a `--name`
on the add.

**Other readers named.** Bench (`crates/app/src/bench/sweep.rs:1348`, `entry_in`) looks an entry up by the model profile id: it
takes the Shadow id or a served name resolved through the profile's rows (the coder checks every `bench run
--model-profile` path in slice 3). Model-info stays the original's (`/model/{m}/model-info` is asked with `shadowOf.id`).
Tags stay the original's.

### Trust boundaries and failure

No new boundary, file, account or right: the same `tune`, the same bff session and `Origin` guards, the manager the only writer
and judge (the bff relays refusals). What fails closed: a bad or taken name, a missing original or source, and any `from` that
fails the entry checks write nothing (judged before the write, under `writing`); an entry the render cannot resolve renders
nothing; a Shadow cannot change its original through any verb (`model-profile-stay-key`), and its name only
through the entry save, judged there (2026-12-16). A Shadow is no new engine
input: the engine reads the render only, and `same-as` never reaches it. Downgrade to a 14 manager: the file is kept and the
Shadow entries render nothing (the models vanish from the instance; documented, not guarded).

### Review of the build (afe791fd, architect, 2026-12-16)

Met: the entry shape and reserved keys (`instance_profiles.rs:36`, `:365`); the save keeping them first and refusing them as
input (`set_entry_keys`, `instance_profiles.rs:444`; `is_reserved_entry_key`, `service.rs:9918`, `:4736`); the node-wide
draws (the add, `service.rs:4559`; each carried entry of a copy, `:4147`; `draw_model_profile_id`, `:3288`;
`draw_instance_profile_id`, `:4164`); the re-key mapping `same-as` (`profile_ids.rs:279`); the render in pool order then file
order with `same-as` and the name keys left out (`assign.rs:252`); the gateway map from the entries
(`gateway.rs:269`); the delete refused on Shadows (`service.rs:3370`); `AddInstanceProfileShadow` and its `As` form on both
transports under `Action::Tune` (`service.rs:4500`, `pipe.rs:535`, `dbus.rs:1947`), the two old adds gone, PROTOCOL 15
(`pipe.rs:95`); the name judged against the charset before it reaches `set_key`, so no caller text builds a line unjudged.

Not met at afe791fd, fixed in 3454f411 (2026-12-16: the step runs only after a clean `migrate_model` and re-key, and
writes nothing for a `models.ini` with no section, `migrate_shadows`, `service.rs:7335`, `:7360`), and it mattered (data,
fail-closed): the start step converted and PRUNED even when the steps it must follow failed.
`migrate_shadows` (`service.rs:6297`, `:6318`) runs whatever `migrate_model` reported and whatever `rekey_profiles` answered;
only the render after it is gated (`:6305`). The design put it after those steps "so `same-as` takes final ids", and its
prune assumes the pool is final. Two cases drop entries for good: `models.ini` absent (`read_models_pool` reads NotFound as
empty, `service.rs:9269`), for one a first start whose `migrate_model` failed before writing it, makes `migrate_to_shadows`
drop every old entry and prune every Shadow (`instance_profiles.rs:210`, `:217`); and a model re-key that failed with its map
on disk leaves pool ids and entry ids out of step, so the entries the retry would re-key are dropped first. The hardware keys
of those entries are lost; the render would have rendered nothing for them anyway, so the loss is the user's tuning, not a
wrong serve. Fix (recommended, one small slice): run `migrate_shadows` only when `migrate_model` reported nothing and the
re-key succeeded (`!rekey_failed`), and leave the file untouched when `models.ini` holds no section; a test of each case writes
nothing. The prune by `same-as` is my design's (this record, "Migration"), so the gap is the design's as much as the build's.

Departures that are recorded above as the build's decisions, none crossing a trust boundary: the POST body and answer, the
default name, the wider name rule, `resolve_entry` and where it runs, the delete args, `shadows` absent when empty. One more,
harmless: the render and the gateway map serve a Shadow with no `display-name` under the original's served name
(`assign.rs:291`, `gateway.rs:279`); no verb writes such an entry, only a hand edit.

### Slices (each leaves a working install; test first, each with its check): all five built in afe791fd

1. **pai-core.** `parse` reads `same-as` and `display-name`; `shadows_of`; the render resolves Shadows and leaves `same-as` out;
   the pure migration function (entries to Shadows, drop of unresolvable ones, prune by `same-as`), its draw node-wide (it holds
   both texts: every id of `instance-profiles.ini` and of the pool is taken). Check: unit tests: a pool with
   the old entries renders byte for byte what `render_profile` rendered before, from the converted file; two Shadows of one model
   render two sections with their names and hardware, the original's keys in both, neither `same-as` nor `display-name`; an entry
   with no `same-as` renders nothing; the migration is a no-op on its own output; with a random source whose first draws
   are a pool section id, another profile's entry id and an instance profile id, the migration skips all three.
2. **manager.** `AddInstanceProfileShadow`, the retired add verbs, the name rules, the entry save keeping the two lines, the
   delete refusal on Shadows, the start step, the gateway's map, PROTOCOL 15, D-Bus and pipe, client and `Backend`; the node-wide
   Shadow draw (the add, and the copy branch drawing a fresh `<s>` per carried entry), the model and instance profile draws
   skipping Shadow ids, and the re-key's model map applied to `same-as` values too (`rekey.rs` maps entry headers, `profile_ids.rs:225`,
   but not `same-as`: a re-keyed hand-added pool section would otherwise leave its Shadows pointing nowhere, pruned at the next pass).
   Check: service tests (a copy, whole and carrying, gives each Shadow a new id no other profile or pool section holds, with the
   source's `same-as`, name and hardware lines, the source untouched; an add whose first draw is a pool section id or another
   profile's Shadow id takes the next; a model profile create whose first draw is a Shadow id takes the next; a re-key of a
   non-generated pool id rewrites the `same-as` of its Shadows; name
   taken or invalid writes nothing; two Shadows of one model in one profile, both rendered; a save keeps `same-as` and the name and
   refuses them as input; deleting the original is refused with `model-profile-assigned` naming both profiles while Shadows exist in two
   profiles and writes nothing, and is allowed after the last Shadow entry is removed; the start migration converts a fixture of today's two-profile install with the same model and
   changes no render digest; a second start writes nothing), one pipe and one bus test of the verb, a gateway test that a Shadow's
   name resolves to its original.
3. **bff, `pai`, bench lookup.** The routes and rows, `shadows` on the model profile read (the delete refusal's data), the api contract page, `pai`'s `--name`, bench's entry
   lookup. Check: route tests with a stub client (201 with `name`, 409 `name`, 422, the old body 400, rows with `shadowOf`, the model read with `shadows`, the delete refused 409 `model-profile-assigned` with its args).
4. **web UI** (designer's brief first, replacing briefs 82, 84 and 85's parts). Check: the brief's tests and the UX check.
5. **docs.** The contract, README, guides, the Duplicate text. Check: docs build.

### Renaming a Shadow (user, 2026-12-16): built (34a 789b6612 manager, 34b 9b13ab90 bff, 34c f6a39c00 web UI; the rename's confirm restarting the instances that serve it, brief 110, 45a73599)

The user's ruling (2026-12-16, replacing "locked afterwards, no rename" of 2026-12-15): a Shadow's name (`display-name` in its
entry `[<p>/<s>]`) can be changed after creation; its `same-as` stays fixed. What stands today (read in the code on
2026-12-16): the entry save `set_instance_profile_model` (`crates/manager/src/manager/service.rs:4691`, `Action::Tune`, the
pool text as revision) refuses `display-name` through `check_entry_values` (`service.rs:8908`: any non-placement key is
`model-profile-stay-key`) and copies the entry's reserved lines from the file (`is_reserved_entry_key`, `service.rs:4742`,
`:9944`); the add judges a name by `checks::model_profile_id` then `check_names_unique` against `profile_shadow_names`
(`service.rs:4519-4522`, `:9927`).

**Options.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. The entry save takes `display-name`** among its values; absent keeps the file's | Manager: one branch in `set_instance_profile_model` and a name helper; bff: the name refusals mapped on the save route; no new verb, transport, client method or `Backend` change | The "reserved keys never from the caller" rule splits: `same-as` stays refused by the unchanged `check_entry_values`, only `display-name` is lifted out before it. An older manager refuses the key (`model-profile-stay-key`), loud and nothing written | **Taken** |
| B. A new verb `SetShadowName(profile, shadow, name)` with `As` form, as the three N3 name setters | Service, pipe, D-Bus, client trait on both transports, `pai-app` `Backend` and its stubs, PROTOCOL 16, a bff route `PUT .../models/{m}/name` through `names::rename` | No revision: a rename and a hardware save are two writes, so the page's entry revision moves under its open form and its next save is `stale-revision` unless the page re-reads | Rejected: more surface for the same check, and two writes where the page has one form |

**Design (A).**

- **Verb and wire.** `SetInstanceProfileModel(profile, model, values, revision)` unchanged in name, arguments and answer
  (`Affected`), on both transports; `values` may now hold one `display-name` (`profile_ids::MODEL_NAME_KEY`, matched
  ignoring case; only that key: `is_name_key` also matches `Name`, `ServerProfile` and `InstanceProfile`, which stay
  refused). Absent, the entry keeps its name, so `pai`'s placement (`crates/cli/src/cli.rs:3117`) and bench's sweep
  (`entry_in`, `crates/app/src/bench/sweep.rs:1347`), which strip the name keys before they send, behave as today. PROTOCOL stays 15: no
  method or shape changes, and the only skew outcome is the old manager's keyed refusal with nothing written.
- **Checks, in order, under `writing`, before any write** (after today's profile lookup, revision compare and entry lookup):
  the `display-name` value, if present, by `checks::model_profile_id` (refusal `invalid-model-profile-id`, an empty value
  included: no verb removes a name), then by `check_names_unique` against the names of the profile's OTHER entries (every
  other entry's id, `same-as` and `display-name`: `profile_shadow_names` with the renamed entry left out), refusal
  `profile-name-taken`. Leaving out the entry itself lets a rename keep its own name in another letter case, or take its own
  id or original, which `resolve_entry` already resolves to this entry alone. Only the first `display-name` is taken out of
  the values; the rest go to `check_shadow_values` (`service.rs`), then `check_entry_device_bound` on llama.cpp. On
  llama.cpp `check_entry_values` keeps `same-as`, `Name`, `ServerProfile` and `InstanceProfile` (no placement key)
  `model-profile-stay-key`; on Strata `strata_cfg::entry_values` refuses `same-as` and `enabled`. More than one
  `display-name` in one call: the second is refused `model-profile-stay-key` on both engines, nothing written (llama.cpp
  through `check_entry_values`, `display-name` being no placement key; Strata through `check_shadow_values` since SE1,
  bf4498ef). Kept over "the last written" (coordinator, 2026-12-18): a second name would be served by the pool's
  last-line-wins reading without the name charset or the uniqueness check; only the pipe and the bus can send two, the
  bff's JSON object cannot. The name's charset bars control characters, `;` and `#`, and every other entry value is
  judged by `checks::model_value_text` on both engines (empty, outer spaces or a control character
  `model-profile-bad-text`, `;` or `#` `comment-markers`: SE2, SE4, bf4498ef; the same rule judges a Strata server
  profile's values, SE6, 0e3bfe63), so the caller's text builds no extra line.
- **Write.** The entry save is a whole-entry write, as it was before the rename (pinned by `ip3b_entry_save_e2e`,
  `crates/manager/src/tests/instance_profile_entries.rs:350-365`): the values sent are the entry's whole placement, so a
  save that sends only `display-name` drops the entry's other keys, as any save that omits them does; the web UI sends
  every value with the name. The entry's lines are rewritten whole (`write_entry_section`): `same-as` from the file, then
  `display-name` (the sent one, else the file's; a hand-edited Shadow with no name line gains one after `same-as`), then
  the values in the order sent. The entry keeps its position among the sections, so the render's order does not move.
  Same right as creating the name (`Action::Tune`), one action record as today.
- **bff.** `PUT /api/profiles/instance/{p}/models/{m}` `{values, revision}` unchanged in path and shape; `values` may hold
  `"display-name"` (`values_of` already passes every string key). The failure mapping tries `names::name_refusal` first
  (`crates/bff/src/names.rs:156`: 409 `profile-name-taken`, 422 `invalid-model-profile-id`, both with `field: "name"`), then
  `write_failure` (`crates/bff/src/instance_pool.rs:1339`) as today. The answer's `revision` is the entry's after the write,
  read back as today, so it moves with the name line. `{m}` is resolved before the write (`entry_id_of`); a page addressed by
  the old NAME 404s after the rename, so the web UI keeps addressing an entry by its Shadow id.
- **Effect.** The write re-renders every instance running the profile (`write_pool`): `models@<id>.ini` holds `[<new>]`
  where it held `[<old>]`, every other byte the same. A running instance keeps serving the old name until it restarts: the
  answer's `running` lists it (`drift_running_using_profile`, `service.rs:5196`), the entry page shows what it shows today
  for any entry save that left a running instance behind ("Saved: restart {0} to apply.", `save-saved-restart-ids`, with the
  restart offer's button, `fe/src/InstanceProfileModelEntry.tsx:1695`, `SaveBar.tsx:56`), and the instance's page its
  pending restart from the launch digest. The rename joins that flow; no new state. Clients that selected the old name lose
  it at that restart and must send the new one. **The gateway caches no name beyond its pull**: every 5 s
  (`crates/gateway/src/run.rs:35`) it takes the manager's answer, whose models are read from the instance's render ON DISK
  (`gateway_models`, `crates/manager/src/manager/gateway.rs:295`, mapped by `served_profiles`, `:269`). So within 5 s of the
  save `/v1/models` lists the new name and drops the old, while the running engine still serves the old one: until the
  restart, the old name is refused by the gateway and the new one is relayed and refused by the engine. The same window
  exists today for any served-name change before a restart (an added or removed Shadow); it is closed by the restart the
  page offers, and the designer's warning text should say clients must switch to the new name.
- **What stays true.** A model profile rename (`set_model_profile_name`, `service.rs:3652`) changes the template's label only
  and moves no served name (the render takes the Shadow's `display-name`; only a hand-edited nameless Shadow falls back to the
  original's). The copy verbs carry the current name. bench.db records names at record time, so earlier runs keep the old
  name. `resolve_entry` stops resolving the old name, so `pai` and `bench run` arguments that used it get
  `no-instance-profile-model`.

**Trust boundaries.** None new: the same bff session and `Origin` guards, the same `tune` right as the add that set the name,
the manager the only judge. An attacker with `tune` could already remove and re-add a Shadow under any free name; the
rename gives no more. What fails closed: a taken or invalid name, a stale revision, and `same-as` in the values, each with
nothing written.

**Slices (test first).**

1. **manager.** The branch in `set_instance_profile_model` and the name helper. Check: service tests: a rename writes the
   new `display-name` line, `same-as` and the hardware keys as sent, the entry at its position among the sections; the render of an instance on the
   profile holds `[new]` and no `[old]`, and the answer names a running instance; a save with no `display-name` keeps the
   name; refused with nothing written: the name of another entry (other case), another entry's id, another entry's
   original, an invalid charset, empty; allowed: the entry's own name in another case; `same-as`, `Name`,
   `ServerProfile` and `InstanceProfile` in the values still `model-profile-stay-key`, the name untouched. No pipe or bus test: the wire is unchanged.
2. **bff.** The save route's name mapping. Check: route tests with a stub client: `display-name` forwarded to the manager;
   409 `profile-name-taken` and 422 `invalid-model-profile-id` with `field: "name"`; the answer's revision is the read-back
   one.
3. **web UI** (designer's brief first): the name an editable field of the entry page's form, saved by its Save, the restart
   offer as today, a warning that clients must switch name. Check: the brief's tests and the UX check.
4. **docs.** The api contract (`fe/briefs/api-contract.md`), `crates/bff/README.md` and `crates/README.md` where they say
   the name is locked. Check: docs build.

`pai` gets no rename command in this work (it can wait: the web UI is the request); its placement path neither sends nor
loses the name.

### Switching a Shadow off (user, 2026-12-16): built and deployed 2026-12-16 (35a 2794c33e, 35b c88f5d3f, 35c 096e7e86, 35d 145f120d and 584eb4e9), PROTOCOL 16

The user's request (2026-12-16): on the web UI a toggle per configuration (a Shadow) switches it on or off. A
Shadow switched off is not visible to clients (llama-server does not serve it, the gateway does not list it) and
stays in its instance profile with every key, so switching it on restores it unchanged. Not to be confused with
the retired `pai model-profile enable|disable` (the per-user `models.ini.disabled` parking, refused under the
manager, `crates/cli/src/cli.rs:2846`) nor with the model profile rows' legacy `enabled` field
(`crates/bff/src/model_profiles.rs:247`): this switch is a Shadow's, in `instance-profiles.ini`.

What stands (read 2026-12-16): the render walks the pool's originals and, per original, the Shadows whose
`same-as` names it (`assign::render_profile`, `crates/core/src/assign.rs:252`); `parse` takes `same-as` and
`display-name` out of `Entry.keys` (`crates/core/src/instance_profiles.rs:371`), so neither reaches the render;
`set_entry_keys` keeps those two lines first (`instance_profiles.rs:450`); the entry save copies the reserved
lines from the file (`is_reserved_entry_key`, `crates/manager/src/manager/service.rs:10012`) and refuses any
non-placement key in `values` (`check_entry_values`, `service.rs:8964`, `model-profile-stay-key`); the gateway's
`/v1/models` is read from each instance's render ON DISK every 5 s (`gateway_models`,
`crates/manager/src/manager/gateway.rs:295`); the manager never asks a running router to reload its presets (no
`?reload=1` caller in `crates/`; `ComponentControl::reload` is systemd's daemon reload); llama.cpp v1.2.0 has no
preset key that hides a model (its preset-only keys are `load-on-startup`, `stop-timeout`, `dedup-cache-models`,
`common/arg.cpp:4885-4903` of the clone), so the switch is the framework's own key. PROTOCOL is 15
(`pipe.rs:95`).

**Where the state lives.** A reserved key of the entry, `enabled = false`, written by the manager only, the line
present only while the Shadow is off (switching on removes it, so a Shadow never switched off is byte for byte
what it is today and no render digest moves at the upgrade). `parse` reads it into `Entry.enabled: bool`
(`false` only for the value `false`, any letter case; no line or any other value is on) and keeps it out of
`Entry.keys`, as `same-as`, so it never reaches the render. Rejected: a third file or a list in `[<p>]` (a second
place to keep in step with the entry, its copy and its removal).

**The render and the gateway.** `render_profile` skips a Shadow that is off: its section is not in
`models@<id>.ini`. The gateway needs no change: it lists only sections of the render, so an off Shadow is gone
from `/v1/models` within its 5 s pull, and a request naming it is refused by the gateway as any unknown model.
Its name stays taken in its profile (`profile_shadow_names` reads every entry), so switching on can never
collide with a name added meanwhile.

**When it takes effect: at the instance's next restart**, as every entry change. The write re-renders every
instance on the profile at once (`write_pool`); a running instance keeps serving the old set until it restarts,
and the answer's `running` lists it (`drift_running_using_profile`, `pair_moved`), so the page offers the restart
as it does after an entry save. Between the switch and the restart the gateway has already dropped (or added)
the model while the engine still serves (or does not yet serve) it: the window the rename and any add or
remove already have. Option rejected for now: ask the router to reload (`GET /models?reload=1`, which drops a
model no longer in any source, `tools/server/server-models.cpp:984`); it would apply to every entry change, not
this one, so it is its own later step if the user wants live changes.

**Switching on is judged like an add.** The fit, the cards and the `load-on-startup` count are judged per
instance on the render (`pair_fit`; `service.rs:9230`): switching on a Shadow that does not fit, or whose
`load-on-startup` exceeds the instance's `ModelsMax`, writes the file and answers `notConverged` naming the
instance, which keeps its last good pair, as an add does today. Switching off frees what the Shadow held, so
it can only converge.

**The verb (PROTOCOL 15 to 16).** New, with its `As` form, right `tune` (`Action::Tune`), on the pipe and
D-Bus, in the client trait and `pai-app`'s `Backend` stubs: `SetInstanceProfileShadowEnabled(profile, shadow,
enabled: bool)` answering `Affected` (`running`, `notConverged`). Under `writing`: the profile
(`ManagerError::NoInstanceProfile`), the entry by its exact id as `SetInstanceProfileModel` takes it
(`no-instance-profile-model`), then one write of `instance-profiles.ini` with the line set or removed; the same
state again writes nothing and answers empty. No revision: the switch writes one line it owns and overwrites
nothing the caller has not seen (an open entry page's revision still moves, as after any write).
Rejected: carrying `enabled` in `SetInstanceProfileModel`'s `values` (no new verb, PROTOCOL unchanged), because
that save is a whole-entry write with the pool text as revision: a row toggle would have to send every
placement value back, and a toggle racing an open form would be `stale-revision` or would drop keys. An older
manager meets an unknown method, loud on both transports (the S17 rule).

**As built** (read 2026-12-16 at 584eb4e9): as designed, with two choices of the build. A Shadow added from an
off entry (`AddInstanceProfileShadow` with `from`) is ON: the add drops the reserved line, the source keeps it
(`s35b_add_from_an_off_entry_makes_an_on_copy`); the whole-profile copies carry it. The bff's `{m}` must resolve
to a Shadow: an original entry (no `same-as`) answers 404 `no-instance-profile-model` with no write asked
(`switch_entry`, `crates/bff/src/instance_pool.rs`). The client trait's default body answers `Other` for a
transport that lacks the verb, so `pai-app`'s `Backend` needed no stub.

**The other writers keep it.** The entry save keeps the line as it keeps `same-as` (`is_reserved_entry_key` and
`set_entry_keys` learn `enabled`), and still refuses it in `values` (`model-profile-stay-key`, unchanged: it is
no placement key), so a hardware or rename save never switches a Shadow on or off. The instance profile copies
(whole and carrying) carry the line with the entry's other keys: a copy is the source as it stands. The start
migration (`migrate_to_shadows`) touches only entries with no `same-as`, so it never meets the line. Removing
the entry removes the line with it.

**The bff.** `PUT /api/profiles/instance/{p}/models/{m}/enabled`, body `{"enabled": <bool>}` (the shape of
`PUT /api/gateway/enabled`), `{m}` resolved by `entry_id_of` as the entry page is, then the manager with the
exact id; answers 200 `{running, notConverged}`. Refusals on the existing `{key, args}` shape: 400
`instance-profile-malformed` (no body, `enabled` missing or not a boolean), 404 `no-instance-profile-named` and
`no-instance-profile-model`, 409 `instance-profile-model-several`, and the session, `Origin`, 403, 502 and 503
answers every write route has (`write_failure`). The reads gain one additive field each: the rows of
`GET /api/profiles/instance/{p}` and the entry page `enabled: bool`, and the model profile read's
`shadows[]` `enabled: bool`. Unchanged on purpose: `usedBy` of the model profile rows and the instance
profile list's `models` still count an off Shadow, since it still references its original and still blocks
the original's delete (`model-profile-assigned`; the user removes the entry to delete the original).

**Edge cases.**
- The last Shadow of a profile switched off: allowed; the instance serves `[*]` alone, as a profile whose
  last entry was removed does today (no refusal exists for that). The web UI says so (designer).
- A Shadow with `load-on-startup = true` switched off: not rendered, so not loaded at the next start and not
  counted against `ModelsMax`; switched on, judged as above.
- Rename of an off Shadow: allowed, the line kept. Delete of its original: refused while it exists, as for any
  Shadow.
- `pai` and bench: no command in this work (the request is the web UI's; it can wait). `bench run` naming an
  off Shadow resolves the entry as today and then meets an engine that does not serve it; a keyed refusal
  there can wait until someone needs it.
- Downgrade to a 15 manager: its `parse` reads `enabled` as a hardware key, so the render writes
  `enabled = false` into the section and the router refuses the unknown key (the instance fails to start,
  loud); its entry save would drop the line. Documented, not guarded, as Shadows' own downgrade.

**Trust boundaries.** None new: the same bff session and `Origin` guards, the same `tune` right as adding or
removing the Shadow (an attacker with `tune` could already remove it), the manager the only writer and judge.
The caller sends a boolean only, so no caller text builds a line. Fails closed: an unknown profile or entry, an
ambiguous `{m}`, a malformed body, each with nothing written.

**Slices (test first, each with its check).**
1. **pai-core.** `Entry.enabled` in `parse`; `render_profile` skips an off Shadow; `set_entry_keys` keeps the
   line after `same-as` and `display-name`; a pure `set_entry_enabled(text, profile, shadow, on) -> String`
   (line written for off, removed for on, the entry at its place, other bytes unchanged). Check: unit tests:
   an off Shadow renders no section while its sibling Shadow of the same original does; `enabled` never in
   a render; on, off, on gives the original bytes back; `enabled = FALSE` is off, `enabled = no` is on.
2. **manager.** The verb and its `As` form on the service, pipe and D-Bus, client trait, `Backend` stubs,
   PROTOCOL 16; `is_reserved_entry_key` with `enabled`; the copy carrying it. Check: service tests: off writes
   the line and the instance's `models@` loses the section and the answer lists the running instance; the same
   state again writes nothing; an unknown entry or profile writes nothing; an entry save keeps the line and
   refuses `enabled` in `values`; a copy keeps the line; switching on a Shadow over `ModelsMax` answers
   `notConverged`; `gateway_models` drops the off Shadow; one pipe and one bus test of the verb.
3. **bff.** The route and the three read fields. Check: route tests with a stub client: 200 with the answer,
   400 for a missing or non-boolean `enabled`, 404, 409 several, 401 without a session; the rows, the entry
   page and `shadows` carry `enabled`; `usedBy` unchanged for an off Shadow.
4. **web UI** (designer's brief first): the switch on each configuration row (and on its page), the restart
   offer from `running`, the last-one notice, how an off row looks. Check: the brief's tests and the UX check.
5. **docs.** `fe/briefs/api-contract.md`, `crates/bff/README.md`, `crates/README.md` (the verb, PROTOCOL 16).
   Check: docs build.

### Questions only the user can answer

1. **A later rename of the model profile.** Today a rename moves the name clients select; with locked Shadow names it does not,
   and a client must be given the new name by adding a new Shadow. Recommendation: accept (it is the ruling, and it protects the
   clients). No other open choice: the name scope, the delete rule and the migration follow from the ruling. The build
   follows the recommendation. Still true after the ruling of 2026-12-16: a model profile rename moves no served name; the
   Shadow's own name is renamed on its entry ("Renaming a Shadow").
2. **The overnight build decisions of 2026-12-16** (listed in afe791fd's message, taken while the user was away): the default
   name for a missing `name`, the wider name rule, the entry resolution and its `instance-profile-model-several`, `shadowOf`
   and `shadows` shapes. Recommendation: keep them (each fails closed: an ambiguous argument writes nothing).
3. **Switching a Shadow off** ("Switching a Shadow off" above): (a) it takes effect at the instance's restart, as
   every entry change (recommended), or live through the router's reload, a separate step for every entry
   change; (b) switching off the last Shadow of a profile is allowed (recommended) or refused; (c) a profile
   copy carries the off state (recommended) or switches every carried Shadow on.

### Settled choices, and what this record decided

User, 2026-12-15: the template and Shadow model above. Architect: the Shadow is the instance profile entry itself (`same-as` and
`display-name` in `[<p>/<s>]`), not a hidden `models.ini` section (one file, no reader of the pool to teach); the Shadow id
unique on the node (no model profile, instance profile or other Shadow holds it), a copy drawing fresh ones (user, 2026-12-15); names unique per
instance profile, charset of a model id, checked at creation (and at a rename since the user's ruling of 2026-12-16, which
replaced "locked afterwards"); the render byte identical for today's shape, so the migration moves
no digest; the delete of an original is refused while any Shadow of it exists (user, 2026-12-15, no cascade); Duplicate on the instance profile page
becomes "Add another Shadow"; the verbs are one new add with `from`, two removed, PROTOCOL 15. Build (afe791fd, 2026-12-16,
decisions of the build recorded in the sections above): a missing name defaults to the served name made charset-safe, then the
first free `_cpNN`; a new name may equal no entry id, original id or display name of its profile; an entry argument resolves
by `resolve_entry` (Shadow id, then display-name and `same-as` matches together, several refused); `shadowOf` is `{id, name}`,
`shadows` absent when none.

## Strata as the second engine (`PLAN.md` steps 13c and 11, R8 and R12; user 2026-11-17, 2026-11-24, 2026-12-16): designed 2026-12-16, four choices decided by the user the same day; S0 to S9 built on Linux 2026-12-16 and 17 (S1 163913b2 to S8c b6b4b1dc, the :8580 switch S9 closed in 6f5a20fc), OOM1 4e0f5684; S10 (Windows) designed 2026-12-23, S10a to S10d built (section (12)), S11 (the archive) open, `PLAN.md` step 38

The user's ask (2026-12-16): "start working to bring in the Strata engine: build, services, packages and configuration
management". Already decided by the user, not reopened here (`PLAN.md` 13c): the manager writes and launches Strata's own run
config (`strata serve`, or `strata runtime start --profile`), not `strata.conf` and `strata-start`; the first milestone runs
and configures (start, stop, restart; server and model keys read and saved through the manager and the web UI); one Strata
server holds one model, set at start (no router, no models preset); the Strata serving :8580 stays untouched until the user
decides the switch, a separate go-ahead; every xtask phase takes a product, `llama.cpp`, `strata` or `pai` (today's
`framework`); Strata's build scripts come from `/mnt/data/git/strata-framework` into xtask.

### What exists (read 2026-12-16)

**The framework, one engine.** `pai-manager` knows one engine, the constant `ENGINE = "llama.cpp"` (`service.rs:573`), which
`known_engine` checks (`unknown-engine`) and `engine_of` falls back to for a record with no `Engine` key (`service.rs:8640`,
`9205`). The unit name is written in each `ServiceControl` method as `llama.cpp@{id}.service` (`dbus.rs:2882-3007`), the
observer's journal match the same (`observer/mod.rs:167`). The instance files sit in one engine folder,
`paths::engine_config_dir()` (`/etc/llama.cpp`, `paths.rs:123`); "the engine is the directory" was chosen for the record and
both pools from the start ("Nodes and instances", option A), and an instance id is meant unique across engines. The launch
(`launch::instance_command`, `launch.rs:308`) builds llama-server's argv from `launch@<id>.ini` and `models@<id>.ini`;
`run-instance`, `wait-ready` and `save-slots` are `pai-manager` subcommands (`manager.rs:195-216`) the engine's unit calls
(`system_files.rs` `instance_unit`). The installed versions are read from `/usr/share/private-ai/llama.cpp/versions/`, files
named `llama.cpp` and `llama.cpp-<runtime>` (`versions.rs`). xtask has two products, `llama` and `framework` (`main.rs`
`Product`), and eight Linux packages (`components.rs`): the engine `llama.cpp` with its unit, its runtimes, and the framework's
four.

**Strata, as strata-framework builds it** (that repo's `README.md`, `docs/architecture.md`, the 00 to 04 scripts; Strata
v0.2.31, installed `strata-framework-hip 0.1.0+strata.0.2.31`). One build per GPU backend, `hip` or `cuda` (Strata's CMake
refuses both at once; no Vulkan engine). `/opt/strata-<backend>/` holds `engine/` (the engine, the picture readers, the ROCm or
cuBLAS libraries; hip also RCCL and `.kpack/` archives), `shapes/<shape>/engine/<package>/` (hip: the shape engines `hy4`,
`inkling2`, `q4_lite`, `nemochonk`), `terminal/<version>/` with `current` (the Python server and CLI with its own CPython), `bin/strata` and
`bin/strata-start`. `strata-start` turns `strata.conf` (`KEY=value`, holding the API key) into a JSON run config in
`$XDG_RUNTIME_DIR/strata/strata.json` (mode 0600) and execs `python serve/server.py --engine strata --config <json> --port <p>`
(`installer/strata-start`). Licence: MIT (`LICENSE` of the Strata clone, carried in `/usr/share/doc/strata-framework-hip/copyright`).

**The run config** (the live one read 2026-12-16, its key left out): `exe` (the engine: `engine/strata` or a shape's), `args`
(the engine's flags: `--pack`, `--native`, `--ple-gguf`, `--expert-profile`, `--mtp`, `--max-context`, `--kv`, `--spec`,
cache and memory flags), `cwd` (the Terminal's version folder: without it the server fails with `FileNotFoundError`, PLAN of
strata-framework 2026-12-15), `tokenizer`, `arch`, `gpu`, `gpus_asked`, `layer_split`, `parallel`, `split_engine`,
`sampling`, `reasoning_effort`, `vision`, `model_name`, `log`, `port`, `host`, `backend`, `env`, `allowed_hosts`,
`reasoning_close_retry`. Two of them (`exe` and `cwd`) pin release paths and broke at each release (strata-framework PLAN,
2026-12-15). Read in the Terminal 0.1.80 (`/opt/strata-hip/terminal/current/serve/server.py`): `GET /health` answers without a
key, with `status`, `loaded`, `model` (line 8288); `/v1/*` asks the key when one is set (`_authorized`, 7950); the key comes
from `--api-key`, else `$STRATA_API_KEY`, which wins over the config's `api_key` (9967; `strata_control/readiness.py:48`);
without a key only `localhost` and IP addresses pass its `Host` check, other names need `allowed_hosts` (7808); the engine's
output goes to the `log` file and nowhere when `log` is unset (`StrataEngine`, line 928: `subprocess.DEVNULL`); a config can make
the server run programs (`before_load`, MCP servers: `runconfig.py` header) and fetch remote images, which `--offline` turns off.
`strata serve --profile CONFIG.json` runs the server in the foreground, takes `--host`, `--port`, `--shutdown-timeout` (0 to
300 s of draining), `--plan` (validate and print the launch, start nothing) and `--engine mock` ("a scripted engine for client
tests, no GPU and no model"); `strata runtime start --profile <saved profile>` starts "a background service under the local
owner host" that outlives the terminal (`strata serve --help`, `strata runtime --help`, 0.2.31).

**The live Strata** (`/etc/systemd/system/strata.service`, written by hand): `User=private-ai`, `SupplementaryGroups=render
video pai`, `ExecStart=/opt/strata-hip/bin/strata-start`, `KillMode=mixed`, `TimeoutStopSec=90`, `MemorySwapMax=0` (an engine
page swapped back in stalled it 90 to 104 s, 2026-11-24/25), `LimitRTTIME=infinity`, `After=llama.cpp.target`, `Restart=on-failure`;
it serves :8580 with a key, through a `PROFILE` run config that names a `q4_lite` component in the service user's home.

### The shape

```text
 pai / pai-bff ──bus or pipe──> pai-manager ─┬─ /etc/llama.cpp/  instances.ini, server@, models.ini, instance-profiles.ini
                                             │      render: models@<id>.ini + launch@<id>.ini  ──> llama.cpp@<id>.service
                                             └─ /etc/strata/     instances.ini, server@, models.ini, instance-profiles.ini
                                                    (no render on disk: judged at create and start) ──> strata@<id>.service
 strata@<id>.service: pai-manager run-instance strata <id>   (as private-ai: renders /run/strata-<id>/run@<id>.json, then)
     └─ exec /opt/strata/<backend>/bin/strata serve --profile /run/strata-<id>/run@<id>.json --host <h> --port <p>
             --offline --shutdown-timeout <s>
            └─ the engine process (exe from the render: engine/strata or shapes/<shape>/engine/<package>/<shape's engine file>)
```

### (1) The engine in the manager: a closed enum, not a plug-in

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. `pai_core::engine::Engine`, an enum `{LlamaCpp, Strata}` with one method per thing an engine provides, a `match` in each** | Every engine-specific place becomes one match arm; a third engine is a new arm the compiler asks for everywhere | None new: exhaustive matches fail the build, not the node | **Recommended** |
| B. A trait object per engine, registered at start | Indirection for two engines | A missing method shows only at run time if defaulted | Rejected: speculative (keep it simple) |
| C. Strata as its own service beside the manager | A second authority over units, polkit, the gateway's list | Two checkers of one port range and one GPU set | Rejected: R8 says later engines fit the same manager |

What an engine provides (each a method of `Engine`, in `pai-core` unless marked; the llama.cpp arm is today's code, moved):

| What | llama.cpp | Strata |
| --- | --- | --- |
| Name (the `Engine` record key, `unknown-engine`) | `llama.cpp` | `strata` |
| Config folder | `/etc/llama.cpp/`, `%ProgramData%\llama.cpp\config\` | `/etc/strata/`, `%ProgramData%\private-ai\strata\config\` (section (12), decision 2) |
| Installed (`versions::installed`) | `/usr/share/private-ai/llama.cpp/versions/llama.cpp` | `/usr/share/private-ai/strata/versions/strata`, `strata-hip`, `strata-cuda` |
| Unit or service (manager, `ServiceControl` takes `(engine, id)`) | `llama.cpp@<id>.service`, `llama.cpp_<id>` | `strata@<id>.service`, `strata_<id>` |
| Server profile keys (typed struct, its render and checks) | `ServerConfig`, `[Server]` | `StrataServer`, `[Server]`: below |
| Model profile keys and Shadow (placement) keys | `MODEL_PROFILE_STAY_KEYS`, `PLACEMENT_KEYS` | two closed lists of Strata's: below |
| Models an instance profile serves | any number | at most one Shadow switched on (`strata-one-model`) |
| Render | `models@<id>.ini`, `launch@<id>.ini` (manager, under `writing`) | `run@<id>.json` in `/run/strata-<id>/`, by `run-instance` at each start (S6 decisions, section 3) |
| Launch (`run-instance`) | exec llama-server (Linux) | exec `bin/strata serve` (below) |
| Ready (`wait-ready`) | the router's `/health` | `/health` answering 200 with `loaded: true`, on loopback |
| Stop | `ExecStop=` `save-slots` (snapshots) | none: `KillMode=mixed`, Strata drains (`--shutdown-timeout`) and stops its engine itself |
| Served names (the gateway, `GatewayConfig`) | the render's section headers | the render's `model_name` |
| Log | the journal | the journal (the server) and the engine's file (below) |

The verbs keep their shapes: an instance id, a server profile id and a profile id name one thing on the node, so the manager
finds the engine from the folder that holds it; the verbs that create (`CreateInstance`, `CreateServerProfile`, a model
profile's create) take the engine, as `CreateServerProfile` already does. `Strata` becomes a known engine only when its
package is installed (its version file present), so a node without Strata refuses `strata` with `unknown-engine` as today.
PROTOCOL bumps once, with the slice that makes `strata` known (an older client never sends it; an older manager refuses it).

**Two readers of what Strata installed, kept on purpose** (13c follow-up, decided 2026-12-17). They answer two questions:

| Reader | Reads | Answers | Used by |
| --- | --- | --- | --- |
| `pai_core::versions::installed` | the version files `/usr/share/private-ai/strata/versions/strata`, `strata-<backend>` | which packages are installed, at which version; Strata listed only with one backend file at least | the bff: `GET /api/engines` (the web UI's version line), the backends a Strata server profile offers, `strata_profiles::listed`, the early `unknown-engine` (`node::installed_engines`); the manager's `known_engine` (the `strata` file) |
| `strata_installed_backends` (manager) | `/opt/strata/<backend>/bin/strata`, a regular file | which backend the manager can exec | the manager only: `strata-backend-not-installed` on a server profile's create, save and copy (`check_strata_server_text`), the launch's gather (`strata_gather`, so the drift read too), the scan's and prepare's one backend (`installed_backend`) |

Why not one: the version files carry the version the web UI shows and the install tree has none; the manager guards what
it execs, so it judges the binary, not a file that says a package once put it there. Joining on the version files would
let a removed or broken backend through every save and fail only at launch; joining on the tree would need a manager call
(or an `/opt` read) for a version line the bff serves without asking the manager. One package ships both (`strata-hip`
holds `/opt/strata/hip/bin/strata` and the file `strata-hip`, section (4)'s table), so on a packaged install they agree.
They differ only on a broken or hand-made install, and each difference fails closed: a version file without its binary
is offered by the bff and refused by the manager (`strata-backend-not-installed`, relayed); a binary without its version
file is refused by the bff (`unknown-engine`) before the manager is asked. A rule for later readers: what is shown or
offered reads the version files; what the manager writes or launches reads the tree. Not on Windows yet: both are
`None` there until S10b (`versions_dir_of`, `strata_install_dir`; section (12)).

**Rules that become node-wide** (each read in both folders under `writing`): an instance id, a server profile id and an
instance profile id are drawn skipping both engines' (DATA-MODEL.md section 1's table gains the second folder); **a port
belongs to one instance of the node whatever its engine** (invariant 4 today says "of an engine": two engines cannot bind one
port either); the engines' range `[Node] EnginePorts` is shared. A model profile and its Shadows stay within one engine (a
Shadow's `same-as` names a section of its own engine's `models.ini`). The profile draws still skip both engines' pools,
since every verb on an existing profile finds its engine from the folder that holds the id (section (8), decisions 1
and 2; corrected 2026-12-16, which first said the profile draws need no change).

### (2) Strata's files, keys and render

The folder `/etc/strata/` holds the same four files as llama.cpp's, in the same formats (one `models.ini` pool, one
`instance-profiles.ini`, one `instances.ini`, `server@<id>.ini` per server profile). Writer, readers and modes as
llama.cpp's (DATA-MODEL.md 2.1). The render `run@<id>.json` is not in it: `run-instance` writes it at each start in the
instance's runtime folder (S6 decisions, section 3), since it names versioned install folders. The
package ships no default instance: a Strata instance needs a model, which no package can name.

- **Server profile** `[Server]` (typed, `StrataServer`): `Name`, `Backend` (`hip` or `cuda`, one of the installed backend
  packages; unset means the only one installed, two installed and unset refused), `Parallel`, `ShutdownTimeout` (s, 0 to
  300, default 30: S5 decisions below), `AllowedHosts`, `AnswerRoom`, `ReasoningCloseRetry`, `Tags`. Address and bind stay the instance
  record's (`Hostname`, `Port`, `Bind`), as for llama.cpp; Strata binds one `--host`, so a `Bind` choice that resolves to
  several literals is refused for a Strata instance (`strata-one-address`), the wildcard allowed.
- **Model profile** (the model's own, in `models.ini`): `display-name`, `shape` (`default`, `q4_lite`, `hy4`, `inkling2`,
  `nemochonk`: which engine program runs it), `arch`, the model's files `pack`, `native`, `ple-gguf`, `native-dense-gguf`, `mtp`,
  `expert-profile`, `expert-profile-save`, `tokenizer`, `mmproj`, the speculation `spec`, `spec-min-p`, the sampling defaults (`temperature`,
  `top-p`, `top-k`, `min-p`, `presence-penalty`, `repetition-penalty`), `reasoning-effort`. Keys are the engine flag's long
  name without `--` where one exists, as llama.cpp's preset keys are.
- **Shadow** (placement and memory, in the entry `[<p>/<s>]`): `gpu`, `layer-split`, `max-context`, `kv`, `expert-cache`,
  `prefill`, `vram-reserve-mib`, `conversation-cache-mib`, `conversation-cache-slots`, `mmap-experts`, `ple-io` and
  `expert-profile-learn` (designed, S8a: section (9)), `vision` (`off`,
  `cpu`, `gpu`), `split-engine` (`off` only in the first milestone: `auto` and `on` run Strata's own Python decision,
  `strata_control.split_engine.apply_run_config`, which the manager cannot run), `replicas`, `adapt-every`, `adapt-swaps`.
- **Closed lists, both of them.** A key outside the lists is refused (`model-profile-unknown-key`, the key), as llama-server
  refuses an unknown preset key. The lists start from the live run config and `build/linux/strata-params.md` (a local
  inventory of 0.1.60.1), and the first slice checks every flag against the engine's own flag list of the packaged release
  (not run for this design: only `strata --help`, `serve --help` and `runtime --help` were). **Never a key**: `exe` and `cwd`
  (the render resolves them from the installed package, so a Strata upgrade breaks no profile), `before_load`, `mcp_servers`
  and anything else that makes the server run a program, `api_key`, `log`, `env` as a free map (DATA-MODEL invariant 14
  holds: an environment variable a user needs becomes a typed key, one per variable, as `MoeCacheDirectIo` did), and a free
  `args` list (Strata's `EXTRA_ARGS`): each flag the user needs becomes a key of the list.
- **Paths.** A key naming a file the engine READS may name any path (the engine runs as `private-ai` and reads only what that
  account may, as llama.cpp's `model` today). A key that makes the engine WRITE (`expert-profile-save`) must sit under the node's models folder or the instance's state folder (`strata-write-path`), or a `pai` member could
  make the engine overwrite another file `private-ai` owns.
- **The render** `run@<id>.json`: the server profile's keys, the record's address, then the one Shadow switched on with its
  original's keys, mapped to the run config: flags into `args` in a fixed order, the rest into their JSON keys; `model_name`
  the Shadow's `display-name`; `exe` resolved to `/opt/strata/<backend>/engine/strata` or, for a shape, the one
  `shapes/<shape>/engine/<package>/<engine file>` of the installed backend package (none or several found: a keyed refusal at the
  render; the engine file per shape: "The shape engines" below); `cwd` to the package's `terminal/current` resolved to its version folder at render time; `backend` the server
  profile's; `log` the instance's engine log (below); no `api_key`. **Its bytes never depend on a JSON map's key order**
  (`serde_json`'s `preserve_order` differs per build here): the render writes the keys in one fixed order, pinned by a golden
  test. An instance profile with no Shadow switched on renders nothing and the launch refuses with `instance-no-model-profiles`, as today.
- **S5 decisions** (2026-12-16, the tester's gaps; each the smallest choice that renders what the live :8580 runs, so the S9
  switch changes no server behaviour). Sources: the strata-framework launcher `installer/strata-start` (`build`, `service`,
  `vision_section`), the live run config's key order (read 2026-12-16 without its key), the Terminal 0.1.80's
  `serve/server.py`, `serve/server_parts/http_api.py` (`sampling_defaults_from_config`, line 522), `strata_cli/cli.py`
  (`serve`, lines 68-88) and `strata_control/runtime.py` (lines 623, 1716).
  1. **Unknown keys.** A `[Server]` key outside its list: `server-unknown-key` (the key), new, since a server key is no
     model profile's; a model profile or Shadow key outside its list: `model-profile-unknown-key` (the key), new.
  2. **Names.** `display-name` is the reserved name key at both levels, as for llama.cpp (the model profile's own name; the
     Shadow's name beside `same-as`): both check functions accept it, and who may set it stays the shared rule
     (`model-profile-name-key`, the Shadow save's lifting). `model_name` is the llama.cpp served-name rule: the Shadow's
     `display-name`, else the original's, else the original's id (so the render's inputs carry the original's id).
  3. **Sampling** goes in the run config's `sampling` object, the one the server reads at start (`http_api.py:522`), with
     the server's names and its checks: `temperature` (>= 0), `top-p` -> `top_p` (0 < x <= 1), `top-k` -> `top_k` (whole,
     1 to 64), `min-p` -> `min_p` (0 to 1), `presence-penalty` -> `presence_penalty` (>= 0), `repetition-penalty` ->
     `repetition_penalty` (> 0), written as JSON numbers in that order, only the keys set, no object when none is.
     `reasoning-effort` -> the top-level string `reasoning_effort`.
  4. **Key order** of `run@<id>.json` is the live run config's, which is strata-start's build then service order:
     `exe`, `args`, `cwd`, `tokenizer`, `lib_dirs`, `arch`, `gpu`, `gpus_asked`, `layer_split`, `parallel`, `replicas`,
     `split_engine`, `sampling`, `reasoning_effort`, `vision`, `model_name`, `log`, `port`, `backend`, `host`,
     `open_browser`, `allowed_hosts`, `answer_room`, `reasoning_close_retry`; a key with no value is left out, except
     `lib_dirs` (`[]` on hip, `[<backend>/engine]` on cuda, whose cuBLAS has no RUNPATH: strata-start), `split_engine`
     (`off`) and `open_browser` (`false`), always written as strata-start does; `env` and `api_key` never. `answer_room`
     is written only as `false` (`AnswerRoom = off`) and `reasoning_close_retry` only as `true` (`ReasoningCloseRetry =
     on`), the server's defaults otherwise (strata-start `service`). `args`: strata-start's `FLAGS` order (`--pack`,
     `--native`, `--ple-gguf`, `--expert-profile`, `--expert-cache`, `--prefill`, `--spec`, `--spec-min-p`, `--mtp`,
     `--max-context`, `--kv`), then the live config's extra flags in its order (`--native-dense-gguf`,
     `--vram-reserve-mib`, `--conversation-cache-mib`, `--conversation-cache-slots`, `--mmap-experts` (a bare flag when
     `true`), `--expert-profile-save`, `--adapt-every`, `--adapt-swaps`), then `--vision` when `vision` is not `off`.
     `vision` (`cpu`, `gpu`) needs `mmproj` and becomes strata-start's `vision` object (`mmproj`, `model` = `native`,
     `exe`, `cpu_exe` on hip, `gpu`, `max_tokens`, `threads` on cpu), `gpu` adding `--vram-reserve-mib 700` unless set.
     For nemochonk the branch is its own (NM, "The shape engines" below): `args` are `--model`, `--ctx`, `--kv` in that
     order, and `vision` (not `off`) writes the keys `nemochonk_vision` and `nemochonk_vision_device` in `vision`'s slot
     instead of the object.
     `gpu` (comma list of card indices) -> the number list `gpu` plus `gpus_asked: true`; `layer-split` -> the string
     `layer_split`; `Parallel` and `replicas` -> numbers.
  5. **Tokenizer**: the model profile's `tokenizer`, else `<pack>/tokenizer` (strata-start `build`); `pack` and `native` are
     required, as strata-start's `PACK` and `GGUF` (since SH2a `pack` only for `default` and `q4_lite`: "The shape
     engines" below).
  6. **Value refusals** (each `Refusal` key, its values): a key with a fixed word set, `not-one-of` (key, value, the set):
     `Backend` (hip, cuda), `shape` (default, q4_lite, hy4, inkling2, nemochonk), `vision` (off, cpu, gpu), `AnswerRoom` and
     `ReasoningCloseRetry` (on, off), `mmap-experts` (true, false); `split-engine` `auto` or `on`:
     `strata-split-engine-off-only` (the value), other words `not-one-of`; a whole-number key outside its range,
     `not-whole-number-in-range` (key, value, low, high: `ShutdownTimeout` 0 to 300, `top-k` 1 to 64); a number key that
     is not one, `not-a-number`; `top-p`, `min-p`, `spec-min-p` outside 0 to 1, `share-out-of-range`; `gpu` not a comma
     list of card indices, `strata-gpu-list` (the value); `Backend` unset with two installed, `strata-backend-unset` (the
     installed ones); `Backend` not installed, or its folder or `terminal/current` missing at the render,
     `strata-backend-not-installed` (the backend); `pack`, `native`, or `mmproj` with `vision` on, missing:
     `strata-model-key-missing` (the key); no shape engine or several under `shapes/<shape>/engine/`:
     `strata-shape-engine` (shape, backend); a write path outside the two folders, `strata-write-path` (key, value); plus
     `strata-one-model` and `strata-one-address` above. Every new key joins `checks::KEYS` and `cli.toml`.
  7. **Writes, stop, browser.** `expert-profile-save` joins the model profile list (the live config saves the learnt
     profile over its `--expert-profile` file in the model's folder), `adapt-every` and `adapt-swaps` the Shadow list;
     `expert-profile-save` is checked at the save (absolute, no `..`, under the node's models folder or the instance's
     state folder) and again at the render on its parent's canonical path, so a symlink a `pai` member plants in the
     models folder cannot point the write elsewhere (`strata-write-path`, fails closed). `ShutdownTimeout` defaults to 30,
     Strata's own `runtime start` default (`runtime.py:623`, `1716`; the design's 60 had no source), and goes on the
     command line as `--shutdown-timeout`, never in the render (a `serve` flag, `server.py:9942`; the run config has no
     such key); the unit's `TimeoutStopSec=330` still covers the 300 maximum. `open_browser: false` always (strata-start;
     the server opens a browser only with `--open`, which `run-instance` never passes, `server.py:10566`).
- **The shape engines** (SH1 9658154c, SH2a 2696c041, 2026-12-18; `crates/core/src/strata_cfg.rs`). Each shape runs its
  own program, which takes its own flags; the flag lists below were read from each program's usage text (`strings -n 6`
  of the 0.1.83 hip package under `/opt/strata/hip/shapes/<shape>/engine/<package>/`, 2026-12-18), not from a start.

  | `shape` | Engine file (`engine_file`) | Folder (`engine_folder`) | Engine-flag keys (`shape_flags`) | `kv` values (`shape_kv`) | Required model keys |
  | --- | --- | --- | --- | --- | --- |
  | `default` | `strata` | `<backend>/engine/` | all of `FLAGS`, `FLAGS_AFTER`, `FLAGS_LAST`, `--mmap-experts`, `--vision` | `fp16`, `int8`, `q4_0`, `k8v4` | `pack`, `native` |
  | `q4_lite` | `strata` | `shapes/q4_lite/engine/<package>/` | as `default` | as `default`, plus `fp8` | `pack`, `native` |
  | `hy4` | `strata-hy4` | `shapes/hy4/engine/<package>/` | `native`, `max-context`, `kv` | `fp16`, `q8`, `auto` | `native`, `tokenizer` |
  | `inkling2` | `strata-inkling` | `shapes/inkling2/engine/<package>/` | `native`, `max-context`, `kv`, `vram-reserve-mib` | `auto`, `fp16`, `fp8` | `native`, `tokenizer` |
  | `nemochonk` | `strata-nemochonk` | `shapes/nemochonk/engine/<package>/` | `pack` (rendered `--model`), `max-context` (rendered `--ctx`), `kv`, `conversation-cache-mib`, `conversation-cache-slots` (both rendered in the args), `ram-gib` (rendered into `user_args`) | `bf16`, `q8_0`, `q4_0` | `pack`, `tokenizer` |

  - **Folder.** A shape's folder is the ONE subfolder of `shapes/<shape>/engine/` that holds the shape's engine file; none or
    several is `strata-shape-engine` (shape, backend). Before SH1 the rule looked for `strata` in every shape, so `hy4` and
    `inkling2` were always refused. The same names are xtask's `shape_exe` and `strata_prepare`'s component ids.
  - **Flags.** Only a key that would emit an engine flag is judged against the shape's list (`emits_flag`: `mmap-experts`
    only when `true`, `expert-profile-learn` only when `on`, the keys of `FLAGS`, `FLAGS_AFTER` and `FLAGS_LAST`), so a
    switched-off form is accepted; sampling, `arch`, `tokenizer`, `mmproj`, `vision`, `reasoning-effort` and the run config
    keys (`gpu`, `layer-split`, `replicas`) are not engine flags and are not judged by shape (`vision` is taken by every
    shape; each renders it its own way: `--vision <mmproj>` in the args for hy4/inkling2, the run config's `vision` object
    for the rest, the keys `nemochonk_vision`/`nemochonk_vision_device` for nemochonk). A key the shape does not take is
    `strata-shape-key` (key, shape); a `kv` value it does not take, `strata-kv-value` (value, shape). Refused, never dropped
    silently (coordinator's call overnight 2026-12-18, for the user to review).
  - **Where it is judged.** At a Strata model profile's create (`judge_strata_model_profile`,
    `crates/manager/src/manager/service.rs:4622`, `check_model_profile` at `:4640`), at every write of Strata's pool for the
    sections that changed (`models_file`, `strata_cfg.rs:897`), and at the render over the model profile and the Shadow
    together (`render_run`, `strata_cfg.rs:638`). A configuration's save (`entry_values`, `strata_cfg.rs:917`) does not
    know the model's shape, so a Shadow key or `kv` the shape does not take is refused at the start, not at the save
    (known limit, `PLAN.md` 13c, SH2c).
  - **Render.** `pack` is not sent when the shape has its own list (`hy4`, `inkling2`), which then needs `tokenizer`
    (`strata-model-key-missing`); `q4_lite` with no `arch` writes `arch = qwen4exp_q4_lite` into the run config (serve
    treats a q4_lite native as Flash-Next otherwise, `PLAN.md` 13c SH2). `vision` on `hy4` and `inkling2` pushes
    `--vision <mmproj>` into the args (SH2b, 4867e6df), the file form read from the shape programs' usage text,
    unverified until a start (`PLAN.md` 13c).
  - Unverified until a start of either shape: which tokenizer serve reads for `hy4` and `inkling2`, and whether `hy4`
    needs `--engram` (`PLAN.md` 13c).
  - **nemochonk** (NM, `PLAN.md` 13c; designed 2026-12-21; the core lists, the render branch, the import branches and
    the manager's kpack export implemented and tested, NM1-NM3; NM5's first start run on this node 2026-12-21 and
    verified; NM6, the RAM and conversation-cache keys, designed below the same day, built in pai-core 2026-12-22 (NM6a-c), not started yet (NM6d); NM4, the web UI,
    remains pending).
    Its program is the ncx runtime, and the flags it
    takes were read from the installed binary's usage text (`strings -n 6` of the 0.1.88 hip package's `strata-nemochonk`,
    and the source it is built from, `engine/src/nemochonk/ncx/ncx_main.cu`); NM5's start confirmed the ones it
    exercised, `--model`, `--ctx`, `--vision` and `--vision-mode gpu` (the record in the NM5 slice below). NM6's three,
    `--conversation-cache-mib`, `--conversation-cache-slots` and `--ram-gib`, are in the same usage text, and what
    `strata serve` does with them was read from the installed 0.1.88 Terminal's own sources (`serve/nemochonk_kind.py`
    `memory_args`, `serve/server.py` `engine_args`, `strata_control/user_args.py`), not from a start. They are a different
    vocabulary from the base engine's and the other shapes': the model file as `--model FILE` (not `--pack`, not `--native`),
    the context as `--ctx N` (not `--max-context`), the KV cache as `--kv`, which takes `bf16`, `q8_0` or `q4_0` (the family
    module's `KV_FORMATS`, default `bf16`; the pack ABI's `fp8` and `k8v4` are not parsed by it), and the picture reader as
    `--vision FILE` with `--vision-mode` (default `auto`). It takes no `--native`, no `--pack`, no `--max-context` and no
    sampling flag: `temperature`, `top-p`, `top-k`, `min-p`, `reasoning-effort` and `gpu` are run-config fields for every
    shape, not engine flags, and stay so. The binary's own context default is 8192; the model's card default is 131072
    (max 1048576), so a profile sets `max-context`.
  - **nemochonk's render.** The generic `FLAGS` loop does not fit (it requires `native` for every shape), so
    `render_run` gives the shape one branch: it requires `pack` and `tokenizer` (`strata-model-key-missing`), never
    `native`, and builds `args` in a fixed order `--model <pack>`, `--ctx <max-context>`, `--kv <kv>` (the last two
    when set); `arch` defaults to `nemochonk` with none set, as `q4_lite` defaults its arch; the `tokenizer` field is
    the profile's (the pack's `tokenizer/` folder; the `<pack>/tokenizer` fallback is not used; NM5's start confirmed
     serve reads the folder: `generated missing tokenizer from .../tokenizer/tokenizer.json`, the path elided). The framework key
    `pack` names the model's `.strata` file for this shape (rendered as `--model`), not a pack folder.
    `shape_flags` is nemochonk's own list (`pack`, `max-context`, `kv`) and `shape_kv` its three, so `native`, `mtp`
    or any other flag key is `strata-shape-key` and a `kv` outside the three is `strata-kv-value`, refused, never
    dropped (SH2). Touchpoints: `check_model_value`'s shape `one_of` list, `shape_flags`, `shape_kv` and
    `engine_file` (`strata-nemochonk`); `engine_folder` is generic over `engine_file` and needs no change.
  - **nemochonk's vision.** Not `--vision` in the args: strata's serve rebuilds the picture reader's flags from
    run-config keys at every start and drops what the args carry (`terminal/serve/nemochonk_kind.py` `_pack_keys`:
    a `--vision`/`--vision-mode` that is not the person's own is dropped, and `--vision <nemochonk_vision>
    [--vision-mode <device>]` is made from the keys). The render therefore writes the run-config keys
    `nemochonk_vision = <mmproj>` and `nemochonk_vision_device = cpu|gpu` from the Shadow `vision` (off: neither;
    cpu or gpu: both), in the slot the `vision` object takes for other shapes; `mmproj` carries the `Vision.strata`
    path and is required when `vision` is not off, as for every shape. `--vision-mode` is serve's to add from the
    device key (the engine's own default `auto` reads on the GPU from a 22 GiB budget, `ncx_main.cu:4722`); the
    framework never writes it, and `nemochonk_vision_ram_gib` stays unmapped (the engine's sizing; NM5's start ran
    `gpu`, where serve added `--vision-mode gpu` and it took, the vision encoder on GPU at 1.68 GiB; the `cpu` path
    and the `auto` rule never ran, so they stay unverified). The Swift-style `vision` object, which needs a `native`,
    is not rendered for this shape.
  - **nemochonk's import.** `pai strata import` takes the shape from the run config's `exe` (a path under
    `shapes/nemochonk/engine/` whose file is `engine_file`: the existing `shape_of_exe` works once `engine_file`
    names `strata-nemochonk`), and `arch`, `tokenizer`, `sampling` and `gpu` as for any shape. Two branches:
    (1) the args. Strata's own launcher and hand-written configs write them in the engine's vocabulary
    (`--model <pack> --ctx N`, `adopt.py:326`), so the choice is (a) refuse `--model`/`--ctx` (`strata-import-flag`)
    and the user rewrites every config into the framework's flag names (`--pack`, `--max-context`, already mapped),
    or (b) **recommended, taken and implemented**: when the shape is nemochonk, `--model` maps to `pack` and `--ctx` to `max-context`
    (`--kv` is already mapped); any other engine flag (`--ids`, `--gen`, `--dmtp5`, ...) stays `strata-import-flag`,
    and on other shapes `--model`/`--ctx` stay refused. (a) costs a rewrite of every config and breaks the round
    trip (a run config the framework itself renders carries `--model`/`--ctx`); (b) costs a shape-gated branch in
    the arg loop and its tests. The user took (b), since the user writes the run config. (2) The run-config keys
    `nemochonk_vision` (a path) and `nemochonk_vision_device` (`cpu`/`gpu`), which strata's own configs use for the
    picture reader: they map to M `mmproj` and E `vision`; another device value is `strata-import-key`
    (`nemochonk_vision_device`); a `vision` object beside them is already refused (its `vision.model` must equal a
    `native` nemochonk has none of), one vocabulary per config. `nemochonk_dmtp5` is refused for now (DMTP5 is
    skipped, user 2026-12-21); mapping it to `mtp` is a later slice.
  - **nemochonk's RAM for parked conversations (NM6, `PLAN.md` 13c; designed 2026-12-21, built in pai-core 2026-12-22 (NM6a-c), not started yet (NM6d)).** The user's ask
    (2026-12-21: "non possiamo usare la ram per gli esperti, ci serve per parcheggiare le conversazioni"): the engine
    must leave host RAM for the conversation cache, as Swift has it (`mmap-experts = true`, 7 slots, 16384 MiB), not
    pin tens of GiB of expert slabs. What NM5's start measured (the instance's `strata.log`, read 2026-12-21): serve
    sized `--ram-gib` itself and the engine pinned 42.17 GiB (`experts: POOL 6176 exact-size hot slots ... pinned RAM
    42.17 GiB`), while the conversation cache stayed off (no ON line; `pinned H2D probe: 28.6 GB/s -> CPU expert pool
    off (copy the slab instead)`; prefill streamed expert slabs over PCIe at 6.0-7.0 GiB/s per chunk even with the
    pool). Why serve pinned: its `memory_args` (`serve/nemochonk_kind.py:316`) drops a `--ram-gib` it finds in the
    run config's `args` and recomputes it at every start from the live free RAM less a reserve (`total, avail =
    _ram_now()`), and appends it; the engine's own default without the flag is the free RAM less 20 GiB. The person's
    own flag survives only in the run config's `user_args` (`strata_control/user_args.py`: the person's options, same
    form as `args`; `engine_args` merges them over the generated ones at every start, and the drop loop skips a flag
    found there: `if flag not in mine`), so a cap the framework renders into `args` would never reach the engine.
    The engine takes `--conversation-cache-slots`, `--conversation-cache-mib` and `--conversation-cache-min-tokens`
    (usage text), and serve's nemochonk branch of `engine_args` returns early, so serve adds no conversation-cache
    flags of its own for this shape: what the run config's `args` carry is what the engine gets.
    - **Decision 1, the pinned-expert-RAM key: (a) taken, a new Shadow key `ram-gib`, rendered into the run config's
      `user_args` as `["--ram-gib", "<n>"]`; (b) refused, the run-config `env` reserve `STRATA_RAM_KEEP_GIB`.** (a)
      is the engine's own flag in the only place serve keeps it. The default of 0 (`ram-gib` unset) renders
      `--ram-gib 0`, and serve passes it to the engine without recomputing it. Zero pinned expert RAM and reads
      from the pack are the intended engine behavior, unverified until NM6d. (b) is a reserve, not a cap: serve
      computes free RAM less the keep at every start (`person_ram_reserve_gib`, `nemochonk_kind.py:306`), so the
      pinned amount drifts with the node's state (NM5: 42.17 of about 43 GiB free) and it cannot say "pin nothing"
      (a keep of 0 is read as no reserve at all,
      and serve still pins free RAM less the resource profile's own reserve: the failure the user rejected, at the
      mercy of whatever else runs). (a) costs: one Shadow key (list, value rule, web UI
      row), a new `user_args` entry in the render, the import mapping back, and NM2's nemochonk goldens; (b) costs
      the same minus the import. A third way, writing `--ram-gib` into plain `args`, is not one: serve drops it there
      and recomputes (read in `memory_args`), so the write is dead. With (a), serve's recompute branch (`if
      "--ram-gib" not in args`) never runs for a framework-rendered config: the render always writes `user_args`
      (`--ram-gib 0` unset, `--ram-gib <n>` set), so serve's own sizing (the "performance" profile, NM5's 42.17) is
      deliberately unreachable through the framework; a word meaning "auto" would be a later key if ever asked.
    - **Value rule of `ram-gib`:** a whole number of GiB, `INT_NON_NEGATIVE` (`0..=i32::MAX`; `checks::whole_number`):
      0 allowed, it is the default; no fractions (the engine takes a float, but serve's 42.17 is serve's own sizing,
      and a person's cap is whole GiB; a finer step is a later change); no upper bound in the framework (the render
      is pure and reads no node RAM; a cap above the RAM fails at the start with the engine's error, the known SH2c
      limit). `ram-gib` joins `SHADOW_KEYS` (19 to 20) and nemochonk's `shape_flags`; `check_shadow_value` gains the
      whole-number arm; `emits_flag` counts it for every value, 0 included (it decides the render). Every other shape
      refuses it `strata-shape-key`: hy4 and inkling2 through their lists, and default and q4_lite (no list) through
      one explicit guard in `check_shape`, since a key in `SHADOW_KEYS` that no branch renders would save and then
      silently do nothing (refused, never dropped, SH2). `ram-gib` is Shadow-only, never a model profile key
      (instance sizing, like `vram-reserve-mib`), and the bff needs no change: the entry save judges in the manager
      through `strata_cfg::entry_values` (`service.rs:10558`), one key list in pai-core, and the fe type guards ignore
      additive reply fields.
    - **Decision 2, the conversation-cache flags:** the two Shadow keys exist since S5 and are judged by shape only
      at the render and the pool writes, so nemochonk needs them in `shape_flags` (`pack`, `max-context`, `kv`,
      `conversation-cache-mib`, `conversation-cache-slots`, `ram-gib`) and the render's nemochonk branch writes them
      into `args` after `--kv`, `--conversation-cache-mib <n>` then `--conversation-cache-slots <n>`, each when set,
      the order of `FLAGS_AFTER` (the base engine's argv order); `shape_kv` and the model keys unchanged. Not keys,
      recorded so nobody adds them by accident: `--conversation-cache-min-tokens` (the engine's default governs until
      a need is measured) and `--cpu-experts` (the engine's pinned H2D probe already decides the CPU pool by
      measurement, NM5's log), both deferred; `--conversation-cache-min-free-mib` is not a flag of this binary at all
      (no such string in the 0.1.88 `strata-nemochonk`). `--vram-gib` stays serve's own sizing, never a key.
    - **Import.** `RUN_KEYS` gains `user_args`: an array imports flag by flag, only `--ram-gib <n>` known, to Shadow
      `ram-gib`; any other flag in it is `strata-import-flag`. In the args loop, nemochonk maps `--ram-gib <n>` to the
      Shadow key in the same shape-gated branch as `--model`/`--ctx`; on other shapes it stays `strata-import-flag`,
      as do `--vram-gib`/`--vram-gib1`. On nemochonk, when both lists carry `--ram-gib`, `user_args` wins, matching
      serve's merge. A repeated flag within either list is `strata-import-twice`. A round trip holds: the framework's
      own nemochonk config carries `user_args` (`--ram-gib 0` or the cap) and imports back to an explicit value.
      Known limit, not widened: `args_written` (a config Strata's app stamped) is still `strata-import-key`;
      serve never stamps the file it runs (no `stamp()` call in `serve/server.py` or `nemochonk_kind.py`), so no
      config of ours ever grows the key.
    - **What only the NM6 start verifies** (a real effect, the user's go-ahead, Swift stopped first: the two do not
      fit the two R9700s together, NM5): (1) the engine accepts `--ram-gib 0` and pins nothing. The failure mode to
      watch: a program may read 0 as unset and fall back to its own rule, which here is the free RAM less 20 GiB
      (the `memory_args` docstring's words for ncx's default); the log's `pinned RAM` figure decides, and if 0 is
      read as unset the fallback (a small cap the user chooses) is a decision for the user. (2) the log's first
      line confirms the argv established by the render and serve's source: `--ram-gib 0` (or the cap) and no
      serve-sized `--ram-gib`.
      (3) the conversation cache is ON with the profile's two values (the wording is the engine's; first start with
      the cache, the framework pins the values, not the words). (4) the expert tier reads from the pack (`ssd_reads`
      in the stats). (5) it answers, and its prefill and decode are recorded against NM5's baseline (prefill streamed
      slabs over PCIe at 6.0-7.0 GiB/s per chunk with the pool; decode is the open cost of reading the pack, and the
      measurement, not a guess, says what it is).
    - **Recommended for instance 609b1812** (its Shadow `[6abb5dce/a87018ca]` holds `gpu = 0,1`, `max-context =
      131072`, `vision = gpu`): add `conversation-cache-slots = 7` and `conversation-cache-mib = 16384`, leave
      `ram-gib` unset (the render writes `--ram-gib 0`): Swift's two numbers, the user's ask, and the default of the
      new key.
    - **NM4 impact** (the web UI, its brief after these lists land): `fe/src/strataShape.ts` mirrors the Rust lists
      (`SHAPE_FLAGS` gains nemochonk with the six keys, `SHAPE_KV` its three), and `ram-gib` cannot ride `FLAG_KEYS`
      alone: `shapeTakes` answers true for every flag key on a shape with no `SHAPE_FLAGS` entry (default, q4_lite),
      while the Rust refuses `ram-gib` there, so the fe mirror needs its own nemochonk-only marker for the key. The
      configuration page gains one row for it (hint: unset uses 0; a whole-GiB cap otherwise); the conversation-cache
      rows exist since S5 and only become effective on this shape; the model form
      is unchanged (no new model key); the UX stub's nemochonk state carries the keys.
    - **Trust boundary, unchanged:** the key reaches the engine only through the same path as every Shadow key, the
      closed-list save (`entry_values`) and the manager's render into `/run/strata-<id>/run@<id>.json` (0700, the
      unit's user); a `pai` member can set a cap for pinned expert RAM, including requesting zero, the same power
      `vram-reserve-mib` has over VRAM today, and nothing new is writable by anyone the path did not already trust.
  - **Slices** (test-first, in order; each done when): **NM1**, the core lists above: a profile with
    `shape = nemochonk` saves with exactly those keys and values, `native`/`mtp`/`vram-reserve-mib` refused
    `strata-shape-key`, `kv = fp8` refused `strata-kv-value` (strata_cfg_tests.rs), and `engine_folder` finds a fake
    install's package folder. **NM2**, the render branch: a golden run config for nemochonk (vision off/cpu/gpu,
    fixed key order) and the hy4/inkling2/q4_lite/default goldens byte-identical. **NM3**, the import branches:
    strata_import_tests.rs pins the shape from the exe, the args per the user's pick, the two vision keys,
    `nemochonk_dmtp5` refused, and the judge refusing before any object is made. **NM6a**, the core lists of NM6
    (before NM4, so the web UI mirrors the final lists): a nemochonk Shadow saves with
    `conversation-cache-slots`/`conversation-cache-mib`/`ram-gib`, `ram-gib` refused on default, q4_lite, hy4 and
    inkling2 (`strata-shape-key`), `ram-gib = -1` and `ram-gib = x` refused by the value rule, 0 accepted
    (strata_cfg_tests.rs). **NM6b**, the render: the nemochonk goldens carry `--conversation-cache-mib` then
    `--conversation-cache-slots` in `args` when set and `user_args = ["--ram-gib", "0"]` (or the cap) always; the
    hy4/inkling2/q4_lite/default goldens stay byte-identical (no `user_args` entry outside nemochonk). NM6a's shape
    refusals are pinned at the render (the helper of the SH2a tests), not at the entry save: `entry_values` is
    shape-blind and keeps accepting a wrong shape's `ram-gib` until the start refuses it, the SH2c limit. **NM6c**, the
    import: `user_args` maps (`--ram-gib` to the Shadow key, another flag `strata-import-flag`), `--ram-gib` in
    `args` maps on nemochonk and is refused elsewhere, and `--vram-gib` is refused. When both lists have `--ram-gib`,
    `user_args` wins (0 there and 8 in `args` imports as 0); a repeated flag within either list is
    `strata-import-twice`. The round trip of the framework's own config is pinned (strata_import_tests.rs).
    **NM4**, the web UI (a designer
    brief first): `fe/src/strataShape.ts`'s SHAPE_FLAGS/SHAPE_KV and `StrataModelForm.tsx`'s SHAPES gain
    nemochonk, the mmproj row shows, the kv hint words the three values; the page offers nemochonk with its three
    rows and the UX check is green; NM4 is the slice left. **NM5**, a start on this node (the user's go-ahead, a real
    effect), **done 2026-12-21**: instance 609b1812 (port 23623) and its profile made by `pai strata import` from the
    official packs (Ultra as `pack`, Vision as `mmproj`, the tokenizer folder, `max-context` 131072, sampling
    1.0/1.0/0.005, reasoning effort high; the server profile cloned from Swift's: Parallel 4, AllowedHosts,
    AnswerRoom, ReasoningCloseRetry; `gpu` 0,1; `vision` gpu). The two do not fit the two R9700s together: beside
    Swift, vision gpu fails `vision load: CUDA: out of memory at cudaMalloc` and vision cpu's plan is 5.87 GiB against
    1.32 GiB free, Swift holding 33.4 of 34.2 GiB per card. With Swift stopped: ready in 15.2 s; `PLAN: context 0.78 +
    trunk 4.33 + state 1.29 (kv_max 1.25) + scratch 0.57 + experts 19.32 (pool 6206) = 28.56 GiB of budget 28.93 GiB`
    (the listed parts sum to 26.29; 28.56 is the engine's own total); vision encoder on GPU 1.68
    GiB; KV plain allocation (`KV cache: plain allocation`; the profile sets no `kv`, so no kv value was exercised;
    the Q4_0 auto-selection lines sit in the failed `vision cpu` attempt's log); experts POOL 6176 slots, 19.56 GiB
    VRAM, 42.17 GiB pinned RAM;
    it answered a chat request (the journal: `done: 63 tokens in 1 s (68.7 tok/s)`) and the gateway listed it on :8580. What only a start verifies,
    recorded above: serve reads the profile's tokenizer folder, `--ctx 131072` and `--vision-mode gpu` took. After
    the check the user asked Swift back: NemoChonk stopped, Swift on :23622 again. NM5 ran after the kpack fix below,
    which the start confirmed. **NM6d**, the start with NM6 built (the user's go-ahead, a real effect; Swift stopped
    first): the five checks in the NM6 record above (the argv, the cache ON with 7 slots and 16384 MiB, pinned RAM
    0 or the cap, the pack tier, an answer) and the prefill and decode figures recorded against the 6-7 GiB/s PCIe
    baseline.
  - **kpack before the first start** (the NM precondition, `PLAN.md` 13c; facts read 2026-12-21, confirmed by NM5's
    start the same day). The ncx package carries
    its own `librocblas.so.5`, `libhipblaslt.so.1` and `librocm_kpack.so.0` under
    `shapes/nemochonk/engine/<package>/`; the device-code lookup those libraries do by default is `../.kpack` beside
    themselves, which for the package is `shapes/nemochonk/engine/.kpack`, nothing there, while the base engine's same
    libraries find `/opt/strata/<backend>/.kpack` (the `rccl_lib_*` archives) and the `blas_lib_*` archives sit in
    `engine/kpack/`. The loader reads `ROCM_KPACK_PATH` and `ROCM_KPACK_PATH_PREFIX` and keeps a `kpack_search_paths`
    list (`strings` of `librocm_kpack.so.0`). The plan's `/opt/strata-hip/.kpack` is the old stack's folder (only `bin`
    and `terminal`); the archives are in `/opt/strata/hip/`. Options: (a) a typed server-profile key the launcher
    exports: a new key through server profile, bff and `pai` for one value fixed by the install; (b) the package
    carries `kpack/` and the launcher exports the variable: the package grows by the archives (this node's are 141 MB in
    `.kpack` and 48 MB in `engine/kpack`) or symlinks them, packaging and launch both change; (c) **recommended, taken
    and implemented**: the
    manager's `run-instance strata` (the unit's `ExecStart`) exports `ROCM_KPACK_PATH` naming the install root's archive
    folders, the backend the instance's
    server profile names: one line in the launch path, every shape (hy4 and inkling2 sit at the same depth, never
    started), no key, no packaging. NM5's start (2026-12-21) confirmed (c) and its value: with the export naming
    `/opt/strata/hip` the engine started and served, the libraries loaded and the experts ran in VRAM (POOL 6176
    slots, 19.56 GiB); (a) and (b) are not needed. What the start does not prove: the engine log carries no kpack
    line, so the loader's finer semantics (the path added to the default search or replacing it, one folder or a
    list, `blas_lib_*` versus `rccl_lib_*`, a glob as the plan's value shows) stay unknown; and the base shape has
    never been started, so the export's effect on it, the one that must not regress, is unexercised too.
  - **Scan and the estimate are out of this slice**: the scan lists Strata's catalog titles and the files it finds
    there (S8d1), and this pack was placed by hand (section (7)); the fit estimate reads GGUF headers, and a `.strata`
    pack is not one. If NemoChonk should join the scan or the estimate, it is a step of its own.
  - **Deferred, can wait**: DMTP5 (`nemochonk_dmtp5` to `mtp`), `nemochonk_vision_ram_gib`, `--vision-mode auto`
    (the 22 GiB rule), the peer-device multi-GPU flags, and, from NM6, `--conversation-cache-min-tokens` and
    `--cpu-experts` (the engine's default and its measured H2D probe govern until a need is shown; keys for them
    would be tuning knobs nobody has tuned). Penalties and logprobs: serve refuses them at request time
    for this shape (`nemochonk_kind.refuse`, logprobs, logit_bias, `repetition_penalty` not 1; server.py:1562-1563),
    the framework shape-checks no sampling key, as for every shape.
- **Model files.** A Strata model is a pack, an MTP runtime and an expert profile beside its GGUF files, which Strata's own
  setup prepares (`strata scan`, `strata downloads`, `strata install`); the framework's Hugging Face download does not. In
  the first milestone the administrator prepares them in the node's models folder (a subfolder per model, written as a `pai`
  member: the folder is 2775 `private-ai:pai`) and the profile names them. Downloads and preparation for Strata: section
  (7), S8d.

### (3) The instance: unit, identity, launch, ready, stop, logs

`strata@.service`, shipped by the `strata` package (section 4), mirrors `llama.cpp@.service` where they agree:

```text
[Unit]   Description=Strata server %i (Private AI Framework); After=network-online.target private-ai-manager.service;
         Wants=network-online.target; ConditionFileIsExecutable=/usr/libexec/private-ai/pai-manager; Before=strata.target
[Service] Type=exec; User=private-ai; Group=private-ai; SupplementaryGroups=render video
         StateDirectory=private-ai/.local/share/private-ai; StateDirectoryMode=0750
         RuntimeDirectory=strata-%i; RuntimeDirectoryMode=0700
         Environment=XDG_RUNTIME_DIR=/run/strata-%i XDG_STATE_HOME=/var/lib/private-ai/.local/share/private-ai/state/%i
         ExecStart=/usr/libexec/private-ai/pai-manager run-instance strata %i
         ExecStartPost=/usr/libexec/private-ai/pai-manager wait-ready %i
         TimeoutStartSec=11min; KillMode=mixed; TimeoutStopSec=330; MemorySwapMax=0; LimitRTTIME=infinity
         ManagedOOMPreference=avoid; Restart=on-abnormal; RestartSec=5
[Install] WantedBy=multi-user.target
```

- **Identity.** The same `private-ai` account as llama.cpp's instances: it already reads the models folder and holds the GPU
  groups; a second account would need its own group plumbing for the same reads (preference: one account; the cost is that a
  compromised engine of either kind reads the other's state, as two llama.cpp instances can today). Not in `pai`: the live
  unit's `SupplementaryGroups=... pai` existed only to read the hand-made `strata.conf`, which this design has no use for.
- **Launch.** `run-instance strata <id>` (the engine named by the unit, and the record must be in that engine's folder, else
  `NoConfig`: fails closed) renders `run@<id>.json` into its runtime folder, moves the previous engine log aside, and on
  Linux execs `/opt/strata/<backend>/bin/strata serve --profile /run/strata-<id>/run@<id>.json --host <h> --port <p>
  --offline --shutdown-timeout <s>` (S6 decisions below). `strata serve`, not `strata runtime start`: the second backgrounds itself "under the local
  owner host" and outlives the terminal (its `--help`), which leaves systemd's main process with nothing to track; the user's
  2026-11-17 decision allows either. `--offline` always (no remote image fetch and no MCP subprocess from a request): an
  instance a request can make fetch a URL is an SSRF lever on the node's network (preference; a key can open it later if asked).
- **Ready.** `wait-ready <id>` (the unit's line unchanged, the engine read from `$MAINPID`'s argv: S6 decisions) polls
  `GET /health` until 200 with `loaded: true`, under the same deadline as llama.cpp's; `/health` needs no key.
- **Stop.** `KillMode=mixed` sends SIGTERM to the server alone, which drains for `--shutdown-timeout` and stops its engine;
  `TimeoutStopSec` = the profile's 300 s maximum plus 30, then SIGKILL to the rest. No snapshot save.
- **Logs.** The server's lines go to the journal of `strata@<id>` (its stdout), read by `journalctl` and by the observer once
  it maps the unit (a slice). The engine writes only to the run config's `log` file (above), so the render sets it to
  `state/<id>/strata.log` under the instances' data root, and `run-instance` moves the previous run's to `strata.previous.log`
  before the exec, as Windows does for llama.cpp's log; two runs kept, no growth past them. The observer reads that file in a
  later slice (it is in `systemd-journal`, not `private-ai`: a read through the manager, or the file's group, decided then).
- **S6 decisions** (2026-12-16, the tester's seams). Sources: the Terminal 0.1.80 under `/opt/strata-hip/terminal/current`:
  `strata_cli/cli.py` (`parser` lines 68-88, `_launch_plan` 915-935, `_serve` 1045-1100, `_serve_foreground` 1030),
  `serve/server.py` (`/health` 8288, `Service.loaded` 4809, the engine started at 10265 before `serve()` opens the port
  at 10541, `MockEngine` 529 with no `alive`), `serve/server_parts/http_api.py` (`Server`, 38-50: one socket, AF_INET6 for a
  literal holding `:`), `strata_control/cfg_paths.py` (`repair`, which rewrites only `components/` paths), `bin/strata`
  (`exec "$PY" "$APP/strata.py" "$@"`); the shipped `strata@.service` (`xtask/src/common/strata_package.rs`
  `instance_unit`); `pai_core::strata_cfg::render_run` (S5).
  1. **Install root.** `paths::strata_install_dir() -> Option<PathBuf>`: `/opt/strata` on Linux, `<data root>/opt-strata`
     under the `PRIVATE_AI_DATA_ROOT` redirect (as `engine_config_dir_of(Strata)` gives `<data root>/strata-config` and
     `bff_cfg::versions_dir_of` `<data root>/versions/strata`), `None` elsewhere until S10 (`run-instance strata` then
     answers `not-on-this-os`). Every reader of `bin/strata`, `terminal/current` and `shapes/` goes through it, the render's
     `RunInputs.install` included. A test lays out `<data root>/opt-strata/<backend>/{bin/strata, engine/strata,
     terminal/current/}` with a fake `bin/strata` script, the pattern of the fake llama-server.
  2. **The render is written at start, not at save** (changes (2): the design had `/etc/strata/run@<id>.json` written by the
     manager). The render names versioned install folders (`terminal/<version>` through the canonicalized `current`, a
     shape's `shapes/<shape>/engine/0.1.80-linux-x86_64-hip-framework/`), so a render written at save breaks at the next
     Strata package upgrade, the failure strata-framework recorded ("broke at each release"); llama.cpp's renders name no
     install path, its exe is found by `run-instance` at start, and this keeps that split. `run-instance strata <id>`, as
     `private-ai`, reads the record, the instance profile, the one Shadow switched on with its model profile, the server
     profile (`/etc/strata` files are 0644 or 0640 group `private-ai`, all readable to it), `manager.ini`'s models folder
     and the installed backends, runs `render_run`, and writes `paths::strata_run_config(id)`: `/run/strata-<id>/run@<id>.json`
     (the unit's `RuntimeDirectory=strata-%i`, 0700 `private-ai`, removed by systemd at stop; the file 0600; under the
     redirect `<data root>/strata-run/<id>/run@<id>.json`, the folder created by `run-instance`). A refusal is the one journal
     line and the start fails (fails closed). One assembly function (`launch::strata_inputs(id)` or the like) serves both
     this and the manager's judgments below. Option rejected: the manager writes `/etc/strata/run@<id>.json` and every
     Strata package postinst restarts the manager to re-render it (a hook in another package, and a window where the
     render names a deleted folder). Cost of the choice: a hand edit of `/etc/strata` (root) reaches the next start, and
     the "restart needed" drift of IP3c has no rendered file to compare for Strata (a digest of the inputs, with S7).
  3. **`serve_args` owns the whole argv after the program**, and the program is `<install>/<backend>/bin/strata`:
     `serve --profile <run config> --host <h> --port <p> --offline --shutdown-timeout <ShutdownTimeout, else 30>`, in that
     order. No `--quiet`: it sends the server's human output to `/dev/null` (`_serve_foreground`), and the journal is the
     instance's log, as strata-start's direct `server.py` run kept it. No `--engine` (the default `strata`; `mock` is never
     reachable from a profile), no `--parallel` (the run config's `parallel` carries it), no `--plan`, `--ready-file` or
     `--output`. `--host` and `--port` duplicate the run config's `host` and `port` on purpose: `serve` passes its own
     flags to the server over the config's (`_launch_plan`), and `wait-ready` reads them from `$MAINPID`'s argv, as for
     llama.cpp. `--host` is one literal or the record's `Hostname`: `Bind = all` gives `bind::resolve`'s one wildcard,
     `localhost` alone gives `127.0.0.1` (the single-socket reading, `bind::single_socket_ip`), any other choice must
     resolve to exactly one literal, else `strata-one-address`. This changes S5's `check_one_address`, which today counts
     `localhost` as two literals on a dual-stack loopback and so would refuse the default create's `Bind = localhost`.
  4. **Readiness.** `strata_cfg::health_is_ready(body)`: the body is a JSON object whose `loaded` is the JSON `true`;
     anything else (`false`, missing, not JSON) is not ready. `manager::strata_health_of(host, port, timeout)`: 200 with
     a ready body is `Ready`, any other answer `Loading`, no answer `Unreachable`. The body the Terminal sends:
     `{"status": "ok", "max_context", "model", "family", "images", "api_key", "image_generation", "loaded", "service":
     "strata"}`, always 200; `loaded` is false only for a lazy start (never rendered) or an engine that died, and the port
     opens only after a non-lazy engine is up, so in practice "answers at all" and "ready" coincide. `wait-ready <id>`
     keeps its unit line and its argv-driven loop: `launch_target` also recognises Strata's main process (after the
     `exec` chain `pai-manager` -> `bin/strata` (sh) -> python, `$MAINPID` keeps its pid; argv[1]'s file name is
     `strata.py` and argv[2] is `serve`) and returns the engine with the host and port, and the loop asks
     `strata_health_of` for Strata, `health_of` for llama.cpp; the socket check (`mainpid_owns_port`) holds, since the
     server listens in its own process (`serve()` starts a thread). No snapshot restore for Strata (no `--slot-save-path`).
  5. **The command line.** `run-instance <id>` stays llama.cpp's (its unit ships in the `llama.cpp` package and is not
     changed). `run-instance <engine> <id>`: `strata` gives a new `ManagerCommand::RunStrata(id)`, `llama.cpp` gives
     `RunInstance(id)`, any other word is refused with the parser's existing error; the arity tells the forms apart.
  6. **The log.** `render_run` already sets `log` to `<state>/strata.log`, `<state>` = `paths::instance_state_dir()/<id>`;
     `run-instance` creates that folder when missing (it owns the data root) and renames a non-empty `strata.log` to
     `strata.previous.log` before the exec. The server's own lines go to the journal of `strata@<id>`.
  7. **Through the manager.** `ServiceControl`'s methods take `(engine: Engine, id: &str)`; the D-Bus implementation names
     the unit with `engine.unit(id)`, never a format of its own; Windows' `ScmService` answers a `ServiceError` for Strata
     until S10; the test fakes record the pair. The manager finds an instance's engine with one helper,
     `instance_engine(id)`: Strata when Strata's `instances.ini` holds `[<id>]`, else llama.cpp (ids are node-wide since S4,
     so at most one holds it); stop, status, boot and remove work on a Strata record even when Strata's package is gone,
     start requires `known_engine`. **Create** (`create_named` with `strata`): the record, the pool and the server profile
     are read in `engine_config_dir_of(Strata)` (a `paths::instance_ini_of(engine, profile)` beside `instance_ini`); the
     server profile must pass `strata_cfg::server_from_ini` with the installed backends (`strata-backend-unset`, ...);
     a Strata server profile has no address, so the profile-address rules (`ServerProfileInUse`, `check_binding` against
     the profile) do not apply, and the record always carries the address: the port given or proposed from the shared
     range, node-wide (S4); the bind judged by decision 3; the section always writes `Engine = strata` (typed id too, so
     `engine_of` never falls back to llama.cpp for it); no render is written and `render_all_locked` stays llama.cpp's.
     `CreateServerProfile` with `strata` writes `server@<id>.ini` in Strata's folder (today it writes llama.cpp's: a bug
     once Strata is known), and `CreateInstanceProfile` writes in the folder of the server profile it names. **Start**
     checks the record holds `[<id>]`, then judges the render with the same assembly (output discarded), so a refusal
     reaches the caller keyed (`strata-one-model`, `strata-backend-not-installed`, `instance-no-model-profiles` with no
     Shadow on, ...) before systemd is asked; `run-instance` judges again for the real write. **Stop** asks the unit, no
     save. **Remove** refuses a running unit as today, removes the unit and the section from Strata's record, and leaves
     `state/<id>` as llama.cpp's remove does. PROTOCOL bumps here unless S4 already did.
  8. **The real check on the node.** Not through an instance: `--engine mock` would need a profile key that swaps the engine
     for a scripted one, a test hook in the shipped surface (rejected). After the user's go-ahead to install the S3
     packages, the coordinator runs, as itself, `/opt/strata/hip/bin/strata serve --engine mock --profile <a run config in
     its scratch> --host 127.0.0.1 --port <free>` and reads `/health`: it shows the packaged Terminal answers in the shape
     `strata_health_of` reads (the mock has no `alive`, so `loaded` is true). The first instance start is S9's, on the GPUs.
- **S6d decisions** (2026-12-17; met at the :8580 switch: `Instances`, `InstanceStates`, `pai instance list` and
  `pai --instance` saw no Strata instance, 0f902a3d was started with the bus's `Start`). Read: `Manager::instances`,
  `check_binding`, `profile_file`, `instance_cfg`, `instance_devices`, `profile_in_use`, `profile_holder`,
  `failure_read_with_run`, `write_file` (`crates/manager/src/manager/service.rs`); `paths::instance_ids`,
  `instance_server_profile`; every caller of `instances()` in `pai-app`, `pai-cli` and `pai-bff`.
  1. **The list.** `Manager::instances()` answers llama.cpp's rows (id order, as today) then one row per section of
     Strata's `instances.ini` whose id is valid (id order), `engine` = `"strata"` (the folder is the engine). An id both
     records hold is llama.cpp's row only (`pai_core::engine::instance_engine`'s clash rule). A Strata row reads Strata's
     two files only, with the same code as llama.cpp's on that text: `port` the section's `Port` (0 when unreadable),
     `hostname`, `bind`, `dynamic_port`, `label`, `instance_tags`, `display`, `instance_profile` from the section, `urls`
     by `instance_urls` on that port; `server_profile` the `ServerProfile` Strata's pool gives the section's
     `InstanceProfile` (a new `paths::instance_server_profile_of(engine, id)`, llama.cpp's being today's function);
     `profile_tags` that file's `[Server] Tags` (read as `strata_server_rows` reads them). The apply states are neutral,
     set on the row, never asked of llama.cpp's helpers: `converged` true, `reason` none, `pending_restart` false. Strata
     has no render pass (decision 2 above); its launch writes an `applied` record (section (10)), and the drift read
     of its rows compares the digest of its inputs (section (10), "The drift read", SD1 to SD3). `Instances` and `InstanceStates` (`dbus.rs`), and the pipe's `ListInstances` and `Instances` (`pipe.rs`,
     moot until S10: Windows has no Strata record) map this list, so they change with it, no signature changes and no PROTOCOL bump (additive rows of an existing engine field).
  2. **The bus's `ListInstances` stays llama.cpp's ids** (`paths::instance_ids`) in S6d1: the bff's `GET /api/instances` and its
     instance write routes key off it and write `"engine": "llama.cpp"` on every row (`crates/bff/src/lib.rs`), so the
     web UI's Instances page is unchanged until S6d2.
  3. **The helpers stay llama.cpp's, by their callers.** `paths::instance_ids`, `instance_server_profile`,
     `profile_file`, `instance_cfg`, `instance_devices`, `profile_in_use`, `profile_holder` serve llama.cpp's render
     pass, memory check, `check_model_files` and `check_address` (a llama.cpp server profile save; a Strata profile has
     no address and its save never calls it, its in-use rule is `strata_holder`). Making them node-wide would hand a
     Strata id to the render pass, which would write `models@<id>.ini` in llama.cpp's folder (rejected). `instance_devices`
     has no Strata meaning: Strata's cards are each entry's `gpu`, judged by Strata's own checks (S5). Two reads do go
     node-wide: **`check_binding`** also walks Strata's record, a Strata section binding its `Bind` resolved over the
     interfaces on its section's `Port` (a section with no valid `Port` or `Bind` binds nothing), so a llama.cpp server
     profile save cannot take a Strata instance's address (ports are already node-wide in `port_taken_on_node`, S4; this
     closes the profile-port path, which does not call it); and **the failure read** (`failure_read_with_run`) asks the
     unit of `instance_engine(id)`, not always llama.cpp's.
  4. **The CLI needs no change for control and listing**: `resolve_instance` and `pai instance list` read `instances()`
     rows, `control` goes to `Start`/`Stop`/`Restart`, which already follow `instance_engine`. Two effects: a bare
     command on a node with one llama.cpp and one Strata instance now asks (`instance-ask`) instead of taking "the only
     one" (accepted: explicit beats a guess between engines); and `pai --instance <strata> server ...` would read and
     write `server@<profile>.ini` in llama.cpp's folder (`server_control.rs` `manager_name`). So `manager_name` refuses
     a row whose engine is not llama.cpp with a new keyed text `instance-engine-strata` (cli.toml; Strata's server
     profile is edited in the web UI), and **the manager fails closed** at the boundary: `write_file` and
     `write_file_if` of an unprefixed `server@<id>.ini` refuse `ServerProfileExists(id)` with nothing written when
     Strata's folder holds that id (`server_profile_home`'s clash rule; today any `pai` member could create the clash
     over the bus). `slot` and `bench` against a Strata instance are not designed: they reach its address and Strata
     answers llama-server's routes as it does (not pinned).
  5. **The bff and web UI.** Every bff reader of `instances()` sees the Strata row in S6d1: the Configurations page's
     "Used by" names the Strata instance and its delete is disabled (correct, wrong today), a Strata server profile reads
     in use (`server_profiles.rs` `user_of`), the logs route accepts its id (S7b's journal by engine), `server.rs` answers
     404 `client-no-instance` (the unprefixed name is missing in llama.cpp's folder). Interim defect: the "Used by" link
     opens an instance page that says `instance-gone`. **S6d2** (bff + web UI, designer's brief first): `GET
     /api/instances` lists every `Instances` row with its own `engine` (the fe already shows the engine line when there
     are two, `Instances.tsx` `manyEngines`), and the brief says what a Strata tile and page offer.
  6. **Tests** (manager unit tests over a `PRIVATE_AI_DATA_ROOT` tree, a Strata server profile id different from the
     instance id): (a) `instances()` gives the Strata row with every field of decision 1, after llama.cpp's; (b) an id
     in both records gives one llama.cpp row; (c) a llama.cpp server profile save whose `Port` is a Strata section's
     port, for a llama.cpp instance with no `Port` of its own, is `AddressInUse` naming the Strata label; (d) the failure
     read of a Strata id asks the fake for `(strata, id)`; (e) a `write_file` of `server@<id>.ini` that Strata's folder
     holds is `ServerProfileExists`, llama.cpp's folder unchanged; (f) `pai-app`: `read_config(Server)` for a Strata row
     answers `instance-engine-strata` and calls no `read_file`. No bus test: both bus verbs map the list unchanged.
     S6d1 is one coder sitting (manager plus the one `pai-app` refusal); S6d2 follows a brief.
- **systemd-oomd: decided (architect, 2026-12-17; 13c, user 2026-11-24): both engines' instance units ship
  `ManagedOOMPreference=avoid` and no other `ManagedOOM*` key; the framework's four services ship none.**
  - Facts ([systemd.resource-control(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.resource-control.html),
    read in `man systemd.resource-control` of systemd 259 here): `auto` (the default) "will not actively use this cgroup's
    data ... However, if an ancestor cgroup has one of these properties set to kill, a unit with auto can still be a
    candidate"; `avoid`: oomd "will only select this cgroup if there are no other viable candidates"; `omit`: it "will
    ignore this cgroup as a candidate"; both need xattr support, and oomd respects them "only ... if the unit's cgroup is
    owned by root" (swap) or root-owned or owned by the monitored ancestor's owner (pressure); they are "not applied
    recursively". [systemd-oomd.service(8)](https://www.freedesktop.org/software/systemd/man/latest/systemd-oomd.service.html):
    only cgroups below a unit set to `kill` are candidates, and only leaf cgroups or ones with `memory.oom.group=1`.
    [systemd.unit(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.unit.html): an unknown option is a
    logged warning, the unit still loads.
  - Measured here (read only, 2026-12-17): systemd 259, `systemd-oomd` active; `-.slice` `ManagedOOMSwap=auto` (Ubuntu's
    `/usr/lib/systemd/system/-.slice.d/10-oomd-root-slice-defaults.conf`), `system.slice` nothing, `user@.service`
    `kill` at 50 % from Ubuntu's `10-oomd-user-service-defaults.conf`, put back to `auto` by the local
    `/etc/systemd/system/user@.service.d/90-oomd-pressure-off.conf`; `oomctl` monitors no cgroup. The instance cgroups
    (`/system.slice/system-llama.cpp.slice/llama.cpp@<id>.service`, `.../system-strata.slice/strata@<id>.service`) are
    owned by root (no `Delegate=`, so `User=private-ai` does not chown them) and hold the engine's processes themselves
    (leaves). `strata@0f902a3d` already reads `ManagedOOMPreference=avoid` (S3, `xtask/src/common/strata_package.rs`),
    `llama.cpp@39740683` reads `none`. So on this node no instance is a candidate today; the key is insurance.
  - Where it bites: Fedora (34 on) ships `ManagedOOMSwap=kill` on `-.slice` (`systemd-oomd-defaults`,
    [Changes/EnableSystemdOomd](https://fedoraproject.org/wiki/Changes/EnableSystemdOomd)): once memory and swap are both
    above `SwapUsedLimit=` (90 % default, [oomd.conf(5)](https://www.freedesktop.org/software/systemd/man/latest/oomd.conf.html)),
    every leaf of `system.slice`, an instance first as the biggest, is a candidate; `avoid` makes it the last one. An
    administrator's `kill` on `system.slice` or `-.slice` elsewhere is the same case. On a node where `systemd-oomd` does not
    run (which distributions install it by default beyond Ubuntu and Fedora, RHEL among them, is not checked) systemd
    still sets the xattr and nothing reads it: no effect, no error. A systemd older than 248 logs an unknown-key warning and
    loads the unit (systemd.unit(5)); every distribution the packages target is newer (Ubuntu 22.04 ships 249: a guess
    from memory, not checked).
  - Options: (a) `avoid` on the instances (chosen); (b) `omit` on the instances: rejected, oomd then kills whatever is
    next biggest (the manager, sshd, a desktop) even when an idle instance is the real cause, the case Strata's
    `serve/oomd_pacer.py` header describes for a terminal, and a node whose only big process is the engine gets no
    relief before the kernel's OOM killer, which ignores the xattr anyway; (c) `ManagedOOMMemoryPressure=auto` written
    explicitly: rejected, it is the default and shields nothing (the quote above), and a drop-in overrides it either way;
    (d) `avoid` also on `private-ai-manager`, `-bff`, `-gateway`, the observer: rejected, they are small (the observer is
    capped at `MemoryMax=256M`), oomd ranks by pressure or swap use so they are picked only after anything bigger, and
    marking every unit `avoid` cancels the preference (the man page: "use avoid and omit sparingly"). The kernel OOM
    killer is out of scope: oomd's keys do not touch it (`OOMScoreAdjust=` would, not asked).
  - **Slice OOM1** (test first; xtask only): `instance_unit()` in `xtask/src/linux/system_files.rs` gains, in
    `[Service]` after `RestartSec=5` or beside it, a comment line and `ManagedOOMPreference=avoid`, the same words
    `strata_package.rs` uses. The tester pins in `xtask/src/linux/system_files_tests.rs`: (1) the `[Service]` section of
    `instance_unit()` has exactly one line `ManagedOOMPreference=avoid`; (2) no line of `instance_unit()` starts with
    `ManagedOOMMemoryPressure`, `ManagedOOMSwap` or `ManagedOOMPreference=omit`; (3) `manager_unit()`, `bff_unit()`,
    `gateway_unit()` and `observer_unit()` have no line starting with `ManagedOOM`. Strata's unit is pinned already
    (`xtask/src/common/strata_package_tests.rs`). Done when: those tests pass, red first for (1). Deploy: the unit ships in
    the `llama.cpp` package, so it reaches this node only with a llama.cpp install, which restarts the running instances
    (the user's go-ahead, not the standing framework deploy); then `systemctl show -p ManagedOOMPreference
    llama.cpp@<id>.service` reads `avoid`. No Windows counterpart: oomd is Linux only.

### (4) Build, packages, install paths

**xtask products.** `xtask <phase> [llama.cpp|strata|pai]` for `build`, `package` and `install`; `configure` writes all three
products' parts. `llama` and `framework` stay as aliases of `llama.cpp` and `pai` (preference: the standing deploy go-ahead
and the docs name `xtask build framework`; an alias keeps them true at no cost). `strata` takes `--backend hip|cuda`,
mandatory for `build`, `package` and `install`, no default, as strata-framework does: each backend is a full engine compile
for all its architectures, and guessing one is the slow mistake. With no product, `build` and `package` keep doing llama.cpp
and pai only (Strata needs its backend).

**What moves from strata-framework** (into `xtask/src/common/strata.rs` and `xtask/src/linux/build_strata.rs`, the Windows
half later): the newest Strata release tag (never a nightly); llama.cpp at the commit Strata pins, in its own clone
`<build root>/strata/llama.cpp` (never the framework's `<build root>/llama.cpp`, which follows the newest release tag); the
engine through Strata's `build_hip_linux.sh` or `build_cuda_linux.sh` with `NO_PACKAGE=1`; the shape engines of hip (`hy4`,
`inkling2`, `q4_lite`, each its own `OUT`, packaged through `package_engine_wrap.py`, which moves to `xtask/strata/`) and
the NemoChonk ncx engine (its own CMake tree `engine/src/nemochonk/hip`, target `ncx`, its own package folder);
`stage_rccl` (RCCL's library closure through Strata's `collect_libs.py`, RUNPATH `$ORIGIN`, the `.kpack` archives of the
configured architectures); the Terminal through `package_terminal.py`. Every design record of strata-framework's
`docs/architecture.md` that shapes the build (build root on ext4, RCCL, the q4_lite shape) is carried as is; its install
records (component folder, `strata.conf` modes) are not, since this design has no `strata.conf` and no copy into a home.
The configure keys (`CFG_GPU_TARGETS`, `CFG_LTO`, `CFG_OFFLOAD_JOBS`, `CFG_BUILD_JOBS`, the cuda variant) become a `[strata]`
part of `config-build.toml`, the build tree `<build root>/strata/<backend>/`, the build root the framework's.

**Packages** (Linux; versions at Strata's release, `<tag>+pai<n>` as llama.cpp's `1.2.0+pai2`):

| Package | Holds | Depends |
| --- | --- | --- |
| `strata` | `strata@.service`, `strata.target` with its `multi-user.target.wants/` link, the tmpfiles line that creates `/etc/strata/` (0755 root), the version file `/usr/share/private-ai/strata/versions/strata` | `Breaks: private-ai-framework-core (<< the release that knows Strata)`, as `llama.cpp` breaks an older core |
| `strata-hip` | `/opt/strata/hip/`: `engine/` (with RCCL and its licences), `.kpack/`, `shapes/`, `terminal/`, `bin/strata`; the version file `strata-hip` | `strata (= same version)` |
| `strata-cuda` | `/opt/strata/cuda/`: `engine/` (cuBLAS), `terminal/`, `bin/strata`; the version file `strata-cuda` | `strata (= same version)` |

The unit is in a package of its own because two backend packages cannot both ship one file (dpkg refuses a file owned by two
packages, [Debian Policy 7.6](https://www.debian.org/doc/debian-policy/ch-relationships.html#overwriting-files-and-replacing-packages-replaces)), and both backends may be installed side by side, as today. Strata's
ROCm and CUDA libraries stay inside its own `engine/` (Strata stages them with RUNPATH `$ORIGIN`), not shared with
`llama.cpp-rocm`: the two engines may need different dist versions, and sharing would tie their upgrades (rejected).
Revised 2026-12-23 by "One copy of the GPU runtimes for every engine": a runtime package named by its dist does not tie them.
**Licences**: Strata's MIT text, Strata's own `notices/` for the Terminal's Python packages, and every ELF library under
`engine/` through the framework's licence table (`xtask/src/common/licenses.rs`): a bundled library it does not name stops the
package. That closes strata-framework's open point "the rest of `engine/` ships no licence texts" (its `docs/architecture.md`,
RCCL record).

**Install path: `/opt/strata/<backend>/`**, apart from the live `/opt/strata-<backend>/` of `strata-framework-hip`, so the
framework's packages install beside it with no file in common (no `/usr/bin` link either) and installing them does not touch the
live service. The alternative, the same `/opt/strata-hip/` with `Replaces: strata-framework-hip`, replaces the files the live
engine runs from, so its install would itself be the switch. Decided: the separate path (user, 2026-12-16).
`xtask install strata --backend <b>` installs the newest `strata` and `strata-<b>` of `.\dist\`; an install is an action with
real effects and needs the user's go-ahead each time (the standing go-ahead covers only the framework's packages).

**Windows**: section (12) (designed 2026-12-23): an administrator's tree found by `HKLM\Software\strata`, the service `strata_<id>` as
`NT SERVICE\strata_<id>`, our MSI later. **macOS**: no Strata (no manager, and
strata-framework builds none).

### (5) Ports, keys, the gateway, the web UI

- **Ports**: from the shared engines' range; Strata's own default (`serve` 8095) is never used, the record always names one.
- **The API key.** The instance's own port has no key, as llama.cpp's instances ("the instances' own ports stay without a key,
  said on the page", the gateway's rulings): API clients use the gateway, which holds the node's keys; the render writes no
  `api_key`, and Strata's `Host` check lets IP addresses and `localhost` through and other names only from `AllowedHosts`.
  The alternative, for clients that call the instance directly with a key (the live :8580 has one): the manager draws a key
  per instance, keeps it in `/etc/strata/keys/<id>` (0600 root), hands it to the unit with
  `LoadCredential=api-key:/etc/strata/keys/%i` ([systemd.exec(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html), "LoadCredential="),
  `run-instance` sets `STRATA_API_KEY` from `$CREDENTIALS_DIRECTORY/api-key` for the server alone, and `GatewayConfig`
  carries it to the gateway's account so the relay authenticates upstream (Strata compares plain keys, so a hash cannot do).
  It costs a secret file, its read verb under `configure`, and a key crossing the bus to the gateway. Decided: no key (user,
  2026-12-16).
- **The gateway** lists a Strata instance's one model under its `model_name` and relays to it as to any backend (its `/v1/models` row has no `source` key and counts by the `strata-` row name prefix: "The table and health"); Strata's
  OpenAI routes are the same paths. Switching engines in an exclusive group (GW6, GW7) works per instance, so a Strata and a
  llama.cpp instance can share a group (the user's "one engine stops, the other starts" on shared GPUs) with no new rule.
- **The bff and the web UI**: `GET /api/engines` (the installed engines and backends, from the version files) lands with the
  slice that makes Strata known; the create forms take the engine; the server profile and entry pages show the engine's own
  keys. Every page change starts from a designer's brief.

### (6) Step 32 (engine-neutral model profiles), and the running Strata

- **Step 32.** Its ruling (user, 2026-12-15): the Shadow is the model's form for one engine, its instance profile in that
  engine's folder, its hardware keys in that engine's terms. This design puts Strata's pool in `/etc/strata/models.ini` with
  Strata's names now, and leaves step 32 to merge the model's neutral half (sampling, chat, speculation) of both pools into one
  with the two real vocabularies in hand; Strata's model files (`pack`, `mtp`, `expert-profile`) are that engine's form and
  would move to its Shadows then. The cost: step 32 migrates two pools instead of one. The alternative, step 32 first, designs
  a neutral vocabulary against one engine only. Decided: Strata first (user, 2026-12-16). Designed with both
  vocabularies (2026-12-18), "Engine-neutral model profiles" below: one neutral record per model in the framework's
  folder, the two pools kept as each engine's form (user, 2026-12-18); Strata's model files stay in its form, not in the
  Shadows.
- **The Strata on :8580 stays as it is** (`strata.service`, `strata-framework-hip`, `/opt/strata-hip/bin/strata.conf`) until
  the user decides the switch. Nothing in slices S0 to S8 stops, starts or edits it, and the packages share no file with it.
  The switch (S9, the user's go-ahead): import its conf into the manager's files (S8), stop and disable `strata.service`,
  enable and start the instance on :8580; rollback: stop the instance, start `strata.service`. Removing `strata-framework-hip`
  and the hand-written unit comes after, again on the user's word. Both engines on one node's GPUs at once is the user's
  placement choice, as today (VRAM, strata-framework findings), not a rule of this design. Done 2026-12-17 (6f5a20fc): the
  import made instance `0f902a3d` (localhost, a drawn port), enabled at boot, and :8580 reaches it; `strata.service` and
  `strata-framework-hip` are still installed until S11.
- **The strata-framework repo is archived whole, and its findings move into this repo** (user, 2026-12-16, against the
  recommendation to keep the repo for its findings). What it holds (`git ls-files`, read 2026-12-16): the 00 to 04 scripts,
  `common.*`, `installer/`, bats tests, `package_engine_wrap.py`, `docs/architecture.md` (498 lines), `docs/findings.md` (1568)
  and `docs/PROFILING.md` (111). The accounting fixtures and checker of its `docs/architecture.md` were designed and never
  committed: nothing to move. Its measurements never reached a bench.db campaign.
  - **Where each part goes** (`docs/AGENTS.md`: a guide is a complete review merged by topic through the `write-docs` skill
    and the `docs` agent, no history, every value traced to a measurement, no local paths, host names or hardware
    identifiers, the site is public):

    | Part of strata-framework | Goes to | By |
    | --- | --- | --- |
    | Engine-wide settings and their measurements (`parallel`, the VRAM reserve and budget, the conversation cache and the park chain, piped reads, `VISION`, sampling with MTP, the 24 h traffic, open levers) and `PROFILING.md` (how to find where time goes) | a new page `docs/strata.md`, page type `engine` (one engine: its settings on the test machine's cards; sections `Engine facts`, `Settings`, `Choices that look better than they measure`, `Profiling`, `Not yet measured (placeholders)`), with its line in `docs/README.md` | `docs`; the new type in `tools/site/` by the tester and coder first |
    | Model-specific findings (Flash-Next on Strata, Qwen4-35B-A3B UD-Q8_K_XL against Ultra, Inkling SQ-20, Hy4-Flash) | a section "On Strata" in the model's page: `qwen3.8_flash_next.md` exists; a new `model` page for Qwen4-35B-A3B only if its findings hold settings, else a section of `docs/strata.md`; the Inkling and Hy4 test plans are plans, so they go to `PLAN.md` (coordinator), not to a guide | `docs` |
    | Card and host facts (the CPU-chipset link at x2, the KFD userptr evictions, THP, the PCIe probe) | `amd_ai_pro_r9700.md` (Runtime prerequisites, Device facts), where llama.cpp's own findings on them already sit; host-only settings without card relevance are dropped | `docs` |
    | Build findings (IPO and ThinLTO on the HIP engine, the crash loop, sccache, offload jobs) | the reasons of the `[strata]` configure defaults in `docs/build-compiling.md`, written with S2 | `docs`, with S2 |
    | `docs/architecture.md`: the build root, RCCL and q4_lite records | already carried by this record (section 4); the install records (component folder, `strata.conf` modes, user or system unit) are obsolete under the manager and are not moved | (done here) |
    | `PLAN.md`'s open items (Strata issue #8991 and its replica router, the owner's open serving choices) | `PLAN.md` step 13c | coordinator |
    | Scripts, tests, `installer/` | not moved: replaced by xtask (S1 to S3), whose tests port the bats tests | (S2, S3) |

  - **Values with no campaign.** A strata-framework value is stated with its date, the method and "not in bench.db", never
    as a campaign citation; the `docs` agent adds that rule's line to `docs/AGENTS.md`. A value that a later `pai bench` run
    on a Strata instance measures again replaces it with its campaign. Paths under `/mnt/data` or `/var/lib/strata`, host
    names (the LAN proxy, the machine's name) and the key are dropped.
  - **When.** The move depends on no script, so it can run now (S0 below). The archive (the repo set read-only, its
    README pointing here) waits for the switch (S9): until then the live `strata-framework-hip` is upgraded only by that
    repo's 03 and 04 scripts, the one path that keeps the running service's `strata-start`.

### (7) Strata's model files: scan, prepare, download (S8d; user 2026-12-16, designed 2026-12-16; S8d1 to S8d6 and S8d8 built 2026-12-17, 6b2e429d to 75b8e528; S8d7, the real prepare on the node, not run)

The user's ask (2026-12-16): the framework fetches and prepares what a Strata model needs, before the :8580 switch (S9),
with progress in the web UI like llama.cpp's downloads; and, the same day, "maybe these steps should run when you assign a
model to a configuration on Strata". Sources, all read 2026-12-16 in the Terminal 0.1.80 under
`/opt/strata-hip/terminal/current`: `strata_cli/scan_cmd.py`, `strata_cli/downloads_cmd.py`,
`strata_control/model_scan.py`, `strata_control/download_service.py`, `strata_control/paths.py` (`state_base`),
`strata_control/prepared_files.py`, `strata_control/qwen4_family.py` (`write_uniform_profile` 1948, `gguf_trunk_view`,
`GGUF_MTP_CHAIN`, `GGUF_PROFILE_FILE`), `strata_control/netpolicy.py` (header), `strata_cli/cli.py` (`install`, 237-243,
`_install` 2250-2270), `setup.py` (header; `CONTROL` 104-113; `--output jsonl` events 1036-1070 and 16380-16395;
`qwen4_prepared_folder` 11962, `qwen4_gguf_fetch` 11971, `qwen4_gguf_prepare` 12058, `qwen4_gguf_mtp_rt` 12108,
`install_qwen4_gguf` 12590; the options 15255-15370); and the hand-run steps strata-framework used for the live models
(`/var/lib/strata/{dl-qwen4-ud-q8.sh, prep-qwen4-ud-q8.sh, mtp-qwen4.sh}` and the Swift model's `build.log`).

**What a Strata model needs beyond its GGUF files** (the "extra steps" strata-framework ran by hand; for a Qwen4 GGUF
build, the only family the live node runs):

| Step | Tool (the Terminal's) | Output | Depends on |
| --- | --- | --- | --- |
| Download the GGUF shards (shard 1, shard 2 = the PLE table), the picture reader | setup.py's resumable downloader, every file pinned by size and SHA-256 | the files | the model build only |
| Trunk view | `tools/qwen4_split_gguf.py --gguf <shard1> --out trunk40[-<quant>].gguf` | the 40-block view the engine reads as `--native` and `--native-dense-gguf` (38.8 GB for Q8_K_XL, about the size of shard 1) | the model build (its `split_args`) |
| Pack | `tools/iq_pack.py --gguf <trunk> --out <pack> --compat-bf16` | `pack/` (dense weights, `tokenizer/`, index): `--pack`, `tokenizer` | the trunk |
| Expert profile | `qwen4_family.write_uniform_profile` | `expert-profile-40x256.bin` (81,944 B): `--expert-profile` | the model's shape (40 x 256) only, except a calibrated table on Intel Arc (`sycl`) or Strix Halo (`gfx1151` under `STRATA_HALO_Q4`): backend and GPU, neither on this node; it is then LEARNT at run time when `expert-profile-save` is set: the workload |
| MTP runtime | the BF16 route `mtp_fetch.py` (only the `mtp.*` tensors of Qwen's pinned revision, about 5 GB, by range requests) -> `mtp_pack.py --experts q8_0` -> `mtp_rt.py`; or, for a build whose draft layer is in its own shard 1, `qwen4_mtp_rt.py --experts native` | `mtp-rt/` or `mtp-rt-blk40/` (about 0.9 to 1.7 GB): `--mtp` | the model build; its draft vocabulary (`--draft-vocab`, default `cjk`, else picked "from the languages of this computer") is a workload choice baked into the folder |

So for this node's backends (hip, cuda) **every prepared file depends on the model build alone**: none on the backend, the
shape engine, the GPU or the instance, except the draft vocabulary (a choice, pinned below) and the expert profile's
learning (an instance's, below). Strata itself keeps them once per build ("ONE stable folder per build", the stamps of
`prepared_files.py` making a second install reuse them).

**Strata's own interfaces, and which one fits a manager-held job.**

| Interface | What it does | Fit |
| --- | --- | --- |
| `strata scan PATH --output json` | Says by content which build(s) a file or folder holds, what is found, `missing`, `optional_missing`, `prepared` (the derived files an install would write), `write_to`; writes only its hash cache under `$XDG_STATE_HOME/strata/scan` | **Used**: the preview before a job, run as the service user, seconds (headers and sizes; `--verify size`) |
| `strata downloads add PATH` | Queues the files a scan says are missing for a build **whose model file is already there** (`primary_found`); a detached worker (`start_new_session`) runs the queue from `$XDG_STATE_HOME/strata/downloads/queue.json` and outlives the command | **Not used**: it prepares nothing (the trunk, pack, profile and MTP runtime are "an install would write"), cannot start a model from nothing, and its detached worker escapes the manager's job (cancel, the one-job rule, the end of the job) |
| `strata install -- <setup options>` with `STRATA_CONTROL_INSTALL=1` | setup.py in the mode the desktop app uses: "installs no Python package and no engine and compiles nothing: it downloads the model files, prepares them with the bundled tools and writes a run config"; everything it writes goes to `STRATA_INSTALL_DIR`; `--yes --no-start --output jsonl` is its documented form "for a program that installs a model": JSON lines `step`, `ok`, `warning`, `progress` (`label`, `done_bytes`, `total_bytes`), `error`, then `done` with `run_config` | **Used**: the job. It downloads what is missing (pinned, resumable, ModelScope or Hugging Face), prepares, and its `done` names a run config whose `args` carry every file path |

Rejected, option B: the framework runs the five tools itself in Rust, as strata-framework's scripts did. It controls every
path, but copies per-family knowledge (which tool, which arguments, which MTP route, the pinned Qwen revision, the stamps)
that changes with Strata's releases (strata-framework's scripts went stale between 0.1.77 and 0.1.80), and covers only
Qwen4. It stays the fallback if S8d's node check (slice S8d7) shows the CONTROL mode cannot run as the service user.

#### The decisions

1. **Where the steps run: on the model, triggered from the Strata side.** The user's question, answered by the table: the
   prepared files are the model build's, not the instance's, so they are made once per build and shared by every Shadow
   of every Strata instance profile that serves that build. The GGUF download stays engine-neutral and as it is (the
   llama.cpp job, its routes and page). The Strata step, **prepare**, starts from a llama.cpp model profile (its `model`
   file and its `mmproj`) when the user adds that model to a Strata instance profile (the user's "assign"), or from the
   model's own page ("Prepare for Strata"). It ends by creating a Strata model profile in `/etc/strata/models.ini` that
   names the files and, when it was started from an instance profile, a Shadow of it there, switched off. Costs: a first
   assignment of a build takes minutes to an hour (the split and pack read about 40 GB; the MTP fetch about 5 GB), the
   second is seconds (Strata reuses its stamped files); the instance profile holds no Shadow until the files are whole, so
   no configuration ever names a file that is not there (no "not ready" state to show or check at start). The alternative,
   a Shadow created at once and marked not ready, needs a state the start must refuse and the page must show, for no gain.
   Rejected also: preparing at the GGUF download for every model (40 GB more per model for llama.cpp-only users).
2. **Who runs it: the manager's download job, a second kind.** The same `Job`, the same jobs list, the same one-job rule
   (`download-busy`: one network and disk heavy job on the node at a time), the same `DownloadsAs`, `CancelDownloadAs`,
   `DiscardDownloadAs` and `GET`/`DELETE /api/downloads` routes; a row gains `engine` (`llama.cpp`, `strata`) and `phase`
   (the last `step` title Strata sent, its own words, shown as data), additive fields the web UI's guards ignore until
   its slice. A new verb starts it, `StartStrataPrepareAs` (configure, as the signed-in user), and a new read previews
   it, `StrataScanAs`: new method names, not new fields of `StartDownloadAs`, since the pipe ignores unknown JSON fields
   and an older manager would run a llama.cpp download with them. PROTOCOL bumps with each verb, since each lands in its
   own slice: 19 carries `StrataScanAs` (S8d2, built: `manager/pipe.rs` `PROTOCOL`), and `StartStrataPrepareAs` bumps it
   to 20 (S8d3).
3. **Under which identity: `private-ai`, by the existing spawner; in a job folder of its own.** The child runs as
   `private-ai` with its groups plus `render` and `video` (`download::account_drop(INSTANCE_GROUP)` and
   `drop_privileges`, the download spawner's drop, factored out in S8d2 and unchanged for downloads: setup.py probes the
   GPU), never root, never a `pai` member; no account means `strata-scan-failed` (reason `strata-scan-why-start`), never
   a child run as root. The program is the installed backend under `paths::strata_install_dir` (`/opt/strata`), never a
   path from a client; the backend is the only one installed: none is `unknown-engine` (`strata`), more than one is
   `strata-backend-ambiguous` (the backends as its arg; no request names one in this first form). Environment cleared,
   then only `PATH=/usr/bin:/bin`, `HOME=<job>/home`, `XDG_STATE_HOME=<job>/state`, `STRATA_CONTROL_INSTALL=1` and
   `STRATA_INSTALL_DIR` (the scan: `<install>/<backend>`, root-owned, so Strata's discovery reads the package and writes
   nothing there; the prepare: the job folder, decision 5); no `HF_TOKEN` (every file Strata pins is in a public
   repository), no proxy variable (decision 10); stdin and stderr null, cwd the job folder. So Strata's per-user state
   (settings, the scan cache, the provenance ledger, its logs, the run config it writes) lives and dies with the job and
   never in `private-ai`'s home.

   **The job folder** (built in S8d2, `strata_scan.rs` `JobFolder` and `ensure_parent`; the prepare uses the same two):
   one per job, `<parent>/<kind>-<32 hex digits from getrandom>` with `home/` and `state/` inside, each created by the
   manager (root) alone with mode 0700 (an existing name, a link included, is an error), then handed to `private-ai` by
   `fchown` on a descriptor opened `O_DIRECTORY | O_NOFOLLOW` (a link there is `strata-scan-why-unsafe`). The parent is
   **`/run/private-ai-strata-scan`** (`paths::strata_scan_parent`; under `PRIVATE_AI_DATA_ROOT` in tests), root-owned
   0755 on tmpfs, made by the manager on first use one component at a time. It is deliberately NOT under the data root
   `/var/lib/private-ai/.local/share/private-ai` (the first form of this decision): `private-ai` owns that folder and
   could rename a planted link into the path between the manager's create and its chown (S8d2 review). The walk to the
   parent refuses, with `strata-scan-why-unsafe`: a component that is a link or not a directory; one not owned by root
   (production only; tests run as their own user); and one writable by group or others unless its sticky bit is set
   (`/tmp`-like folders keep each entry to its owner). The folder is removed (`remove_dir_all`, which does not follow
   links) only after the child's whole group has been killed and reaped, on every path, by drop order. A reboot empties
   `/run`, so a manager crash leaves at most one folder until then.

   **The run.** The child starts in its own session and process group (`setsid` in `pre_exec`, one system call). The
   leader is waited with `WNOWAIT` so its pid cannot be reused as a group id; at the bound, past the cap, and after the
   leader has ended, the whole group gets `SIGKILL` (`killpg`), so a grandchild (the downloader, the packer) never
   outlives the job; the reader thread is never joined, so a grandchild holding the pipe cannot hold the manager.
4. **Where the files land: `<ModelsDir>/strata/`.** The job passes `--data-dir <ModelsDir>/strata` and `--models-dir
   <ModelsDir>/strata/models`, both from the node setting read under the jobs lock at the start (NS6a, as the llama.cpp
   job), and Strata lays out inside it (`models/<family>/prepared/<quant>/` for the trunk, the profile and the MTP runtime
   of a prepare from files it was given, `packs/<tag>/` for the pack; its own layout, not ours). The GGUF files a prepare
   starts from stay where the llama.cpp job put them (`models/`, `mmprojs/`) and are passed by role: `--gguf-dir <folder
   of shard 1> --gguf-file shard1=<path> --gguf-file shard2=<path> [--gguf-file mmproj=<path>]` ("used where it is: never
   copied, renamed or changed", setup.py's help). Files are owned `private-ai`, group `pai` by the folder's setgid bit,
   readable and writable by `pai` members through the default ACL, like every downloaded file (DATA-MODEL.md 2.1).
   The whole `strata/` subtree is Strata's: the llama.cpp job never writes there, `adopt_cache` never reads it.
5. **The command.** `bin/strata install -- --family <F> --model <M> --gguf-dir <d> --gguf-file ... --data-dir <r>
   --models-dir <r>/models --yes --no-start --output jsonl --mtp on|off --vision no|gpu --draft-vocab cjk --source
   huggingface`, plus `--custom-label <name>` when the scan's build is `custom` (a fine-tune Strata has no pin for, as the
   live Swift model). `F` and `M` are the scan's `family` and `model` of the build the user chose, re-read by the manager
   from a fresh scan at the start (never taken from the client), and each argument is one argv entry (no shell). Pinned
   choices, decided 2026-12-16: `--draft-vocab cjk`, Strata's own default, so the shared MTP folder does not depend on the
   service's locale (the user); `--source huggingface`, one host to allow (the coordinator; Strata's `auto` measures
   ModelScope too, every file SHA-256 pinned either way).

   **How it is started (amended 2026-12-17, from Strata's source, before S8d3).** `strata install` cannot be the program
   when `STRATA_INSTALL_DIR` names the job folder: its launcher looks for the installer at `$STRATA_INSTALL_DIR/setup.py`
   and fails "this folder has no installer" when it is not there (`strata_cli/cli.py` `_install`, 2241-2264, the
   Terminal 0.1.80 the package installs at `/opt/strata/<backend>/terminal/current`); left unset, it picks Strata's own
   discovered install folder, outside the job (`launch/catalog.py` `install_root`). What `_install` then does is one
   call: the Terminal's own Python on `setup.py --setup <options>`, cwd the Terminal folder, with
   `STRATA_CONTROL_INSTALL=1`, and setup.py writes everything it writes to `STRATA_INSTALL_DIR` in that mode (setup.py
   104-114, `home()`). Options: (a) **the job runs that call itself**: `<install>/<backend>/terminal/current/python/bin/python3
   <install>/<backend>/terminal/current/setup.py --setup <the options above>`, cwd that Terminal folder, the environment
   of decision 3 with `STRATA_INSTALL_DIR=<job folder>` and `PYTHONNOUSERSITE=1` (what Strata's own launchers add:
   `launch/runner.py` 2107); both paths are fixed under the root-owned package, never a client's; costs: two paths of
   Strata's layout in the framework (the `terminal/current` link and `python/bin/python3`), checked to be regular files
   under the install before the spawn, a missing one `strata-scan-failed` with `strata-scan-why-start`; (b) a link
   `setup.py` in the job folder so `strata install` finds it: relies on Python resolving the link for `ROOT`, a trick
   that breaks silently with a Strata change; rejected; (c) `strata install` with `STRATA_INSTALL_DIR` unset: Strata's
   state and run config land in a discovered folder the job does not own; rejected. **Recommended (a)**; S8d7 confirms it
   on the node, with option B of this section still the fallback.
6. **Progress, cancel, discard.** `progress` lines set the row's `done` and `total` (the current label's; a new label
   restarts them, as each file of a llama.cpp job does), `step` sets `phase`, `error` the failure text, `done` ends it.
   Lines are capped as the llama.cpp child's (`REPORT_CAP`, 1 MiB a line). Cancel: SIGTERM to the child's process group,
   then SIGKILL after the job bound (`JOB_EXIT_BOUND`, 30 s); the row ends `Cancelled`; Strata's partials
   (`<file>.part`, `<file>.part.chunks`) stay, and a retry resumes them (setup.py's downloader). The job folder never
   outlives its job (decision 3: removed once the group is reaped and the run config read), so a failed or cancelled
   job keeps nothing there. Discard (no job running, as today): removes every `*.part` and `*.part.chunks` regular file
   under `<ModelsDir>/strata/` (never a whole file, never a link followed), and any `prepare-*` folder left under the
   parent by a manager that died mid-job; a half-made prepared file is left, since Strata's stamps make the next run
   make it again (`prepared_files.py`).
7. **The end: the model profile, from Strata's run config.** On `done` with exit 0, the manager reads the run config the
   `done` line names, which must be inside the job's folder (canonical path), at most 1 MiB, JSON. From it, and nothing
   else: `pack`, `native`, `native-dense-gguf`, `ple-gguf`, `expert-profile` (the values after the flags `--pack`,
   `--native`, `--native-dense-gguf`, `--ple-gguf`, `--expert-profile` in the run config's `args` list:
   `qwen4_family.py` 1987-1992 `gguf_engine_args`), `mtp` (the top-level key `qwen4_mtp`, the family's `MTP_CONFIG_KEY`,
   never an `args` flag: setup.py 12759, `qwen4_family.py` 880), `mmproj` (the top-level `vision` object's `mmproj`:
   setup.py 12750-12757), `tokenizer` and `arch` (top-level keys: setup.py 12723-12732), `shape` (from the top-level
   `exe`, setup.py 8253-8268 `engine_exe`: `component:strata-<shape>`, optionally `/<program>` after it, names a shape's
   engine and maps back by Strata's own rule, `strata-q4-lite` to `q4_lite`, `strata-inkling` to `inkling2`:
   `strata_control/shape_engine.py` 92-96 `component_id`, 99-110 `shape_of_component`, 122-124 `reference`;
   `component:strata-engine` and any other `exe` are `default`, as before; a path `exe` is written only for `--build`
   or outside Strata's Control, which the job never runs). Every path value must be absolute, pass
   `writable_result_text` (no control character, no bracket), and resolve canonically to a regular file or folder under
   `<ModelsDir>/strata/` or be exactly one of the GGUF files the job was given: else the job fails
   `strata-placed-path-refused` with the path (`pai_core::strata_prepare`; renamed from the design's
   `download-placed-path-refused` to the code's key, DM6, 2026-12-18), nothing written. No other key of the run config is carried (no `args`
   tuning, no `env`, no `sampling`: the user sets those on the profile and its Shadows; setup's context and KV choices
   are for its own start, which the framework never runs). Then, under `writing`, the Strata model profile is drawn and
   written with S5's checks (`model-profile-unknown-key` and the rest), named by the request (`model-profile-name-taken`
   judged at the start, as the llama.cpp job does), and, when the request named a Strata instance profile, a Shadow of it
   is added there by the add's own rule (section (8), decision 7, changed 2026-12-16 from "always off"): on when the
   profile has none on, else switched off, so the one-model rule leaves the choice of which Shadow is on to the user. The
   add's rule includes its name (SD107, 2026-12-17; the first build named the Shadow by its drawn id, a defect against
   this rule, since a Strata Shadow's `display-name` is the `model_name` Strata serves, `strata_cfg.rs` `render_run`):
   the Shadow's `display-name` is the job's `name` (already judged by `check_name(Kind::Model)`, the Shadow name
   charset), else the first free `<name>_cp01` to `_cp99` (`instance_profiles::shadow_name_candidates`), judged with
   `check_names_unique` against `profile_shadow_names` of the profile under the same `writing` hold; when all hundred are
   taken, the drawn id, as before (the job never fails on a name). The profile and the Shadow are set on the row only once both are written, so a done row always names them;
   the row also carries the name the Shadow took (`shadow_name`, SD107 below), the value written, not re-read.
   `expert-profile-save` is never set by the job: learning is a choice per instance (below).
8. **The preview: `StrataScanAs(profile)`** (configure; built S8d2, `manager/strata_scan.rs`, D-Bus
   `StrataScanAs(s principal, s profile)` and the pipe's `StrataScanAs`, PROTOCOL 19; the `As` form only). The manager
   runs `<install>/<backend>/bin/strata scan <model> --output json --verify size` (each one argv entry) under decision
   3, bounded at 60 s (`SCAN_BOUND`) and capped at 1 MiB of stdout (`SCAN_CAP`), and answers Strata's JSON text as it
   came once S8d1's `parse_scan` accepts it; the clients parse it into `ScanAnswer` (builds: title, family, model,
   `custom`, `can_start`, found files by role, `missing`, `optional_missing`, `prepared`, `problems`). The free space of
   `<ModelsDir>` is NOT in the answer (the first form of this decision said it was): S8d5 decides where the web UI gets
   it. `<model>` is the **llama.cpp** model profile's `model` file (decision 1: a prepare starts from a llama.cpp model
   profile, and S8d6 lists those); a Strata model profile has no `model` key (`strata_cfg.rs` `MODEL_KEYS`).
   **Not met in 2949daf8**: the built verb looks the profile up in Strata's pool (`/etc/strata/models.ini`,
   `engine_config_dir_of(Engine::Strata)`), where no profile written through the manager can hold `model`, and its tests
   plant one by hand (`tests/s8d2_strata_scan.rs` 122); the fix (S8d2b, before S8d3) reads llama.cpp's pool, and the
   test pool goes to `/etc/llama.cpp/models.ini`. Refusals, every one keyed (`checks.rs`, texts in `cli.toml`):
   `no-model-profile-named` (the profile); `strata-profile-no-model` (it names no model file); `strata-model-path-bad`
   (the file is not an absolute path; no child runs, so a value starting with `-` cannot become an option);
   `unknown-engine` (`strata`: no Strata package installed, as S4); `strata-backend-ambiguous` (decision 3);
   `strata-scan-nothing` (exit 5, or an answer with no build: Strata's `problems`, control characters dropped, each at
   most 200 characters, at most three, joined, else `strata-scan-nothing-reason`); `strata-scan-failed` with a reason
   KEY as its first value, rendered by the client (`checks.rs` `scan_reason`), never Strata's text:
   `strata-scan-why-exit` (any other exit, its code as the second value), `-signal`, `-answer` (not UTF-8 or not the
   JSON form), `-cap`, `-bound`, `-start` (no account, no randomness, a folder or spawn that failed) and `-unsafe`
   (decision 3's folder rule).
9. **Refusals at the start of a prepare**, all before a job is registered: every refusal of decision 8 (the start runs
   the same scan, so the same keys and the same `strata-scan-failed` reasons); `strata-scan-nothing`; `strata-build-unknown`
   (the build index the client chose is not in the fresh scan); `strata-files-missing` (the chosen build's required
   `missing` files, by name: in this first form the GGUF files come from the llama.cpp download, so a missing shard is
   fetched there first; Strata itself still downloads the MTP tensors it builds from); `strata-instance-profile-unknown`
   (new: an instance profile named that is not in `/etc/strata/instance-profiles.ini`); `model-profile-name-taken`;
   `download-busy`; `not-on-this-os` on Windows until S10.
10. **Network.** Today neither job uses a proxy: the llama.cpp child is started with `env_clear()` and only `HF_TOKEN`
    (`download.rs`), the manager's unit sets none, and no file of the framework names one. The Strata job does the same,
    so it goes out directly to `huggingface.co` (the GGUF it is given are local; the MTP tensors from
    `Qwen/Qwen4-35B-A3B` at the pinned revision). Decided (coordinator, 2026-12-16): no proxy setting; this node reaches
    `huggingface.co` directly (the manager's own Hugging Face download ran that day at about 160 MB/s). Strata honours
    `HTTPS_PROXY` "as with `urllib.request.urlopen`" (`netpolicy.py`), so a node behind a proxy would need one node
    setting both jobs pass the same way: not designed until a node needs it.
11. **The expert profile's learning stays per instance** (not in S8d's slices; for S8 and S9). The job writes the uniform
    seed beside the pack and the model profile names it as `expert-profile`; it never sets `expert-profile-save`, which a
    model profile shares between every Shadow: two running instances of one build would then write one file. The live
    :8580 learns into its model folder (`--expert-profile-save` = `--expert-profile`); its import (S8) must point the save
    at the instance's state folder (`strata-write-path` already allows it), and the render should then read the saved file
    when it exists: decided with S8 (2026-12-17, section (9) decision 6): a Shadow key `expert-profile-learn`, the render
    saving to and reading from `state/<id>/expert-profile.bin`, no path typed.
12. **After a prepare, the offer to delete the llama.cpp copy** (user, 2026-12-16: "offer to delete it"; the model then
    runs only on Strata). What Strata no longer needs is shard 1 alone: the trunk view replaces it as `--native`, while
    shard 2 (the PLE table, `ple-gguf`) and the picture reader (`mmproj`) stay named by the Strata model profile. Of the
    copy, nothing else goes: the delete is the existing **`DeleteModelProfileWithFilesAs`** of the llama.cpp model profile
    the prepare started from, role `model` (CM3b, `remove_files.rs`; `DELETE /api/profiles/model/{id}?files=model`),
    with one rule added to it: **a file a Strata model profile names is never deleted and never makes the delete
    refuse**; it is kept and named back, beside `outside`, in a new `kept` list. "Names" means any file key of
    `/etc/strata/models.ini` (`pack`, `native`, `ple-gguf`, `native-dense-gguf`, `mtp`, `expert-profile`,
    `expert-profile-save`, `tokenizer`, `mmproj`), compared canonically, and a shard counts alone: today the verb treats a
    split model as one entry and removes all its shards, so the rule makes it judge shard by shard, keeping shard 2 and
    removing shard 1. The verb's other refusals hold unchanged: `model-profile-assigned` while any llama.cpp instance
    profile lists the model profile (the user's "refused while a llama.cpp instance profile still names the model"),
    `model-profile-file-shared` for a file another llama.cpp profile links, `no-model-profile-named`. The section, its
    tags and its origin row go with the file, as today, so no llama.cpp profile is left naming a missing file. The files
    go through the existing `RemoveSpawner` child as `private-ai`. Why the existing verb and not a new one: it already
    owns the refusals, the privilege drop, the origin rows and the containment to the four subfolders; a second delete
    path would need all of them again. Where the offer lives: the done row of a Strata prepare in the web UI (the size it
    frees, `model-profile-assigned`'s instance profiles named when the delete is not yet possible) and the llama.cpp model
    profile's own delete, which then shows the kept files; the confirm says the model will run only on Strata. A prepare's
    done row knows its source profile (the request's), so no new record links the two profiles.

**What it keeps, moves, removes.** Keeps the llama.cpp download, its routes, its page and `model-origins.ini` untouched
(the delete of decision 12 changes only which files it removes);
keeps the one-job rule and the jobs list, now holding two kinds; adds two verbs, two child command lines, the `strata/`
subtree of the models folder, the root-owned job folder parent `/run/private-ai-strata-scan`, and the Strata model profile and Shadow written by the job. Removes
nothing. Strata's own `strata downloads` queue is never used, so no Strata download outlives a manager job.

**Trust boundaries of S8d.**

| Boundary | Who authenticates whom | What the attacker on the outer side can do | Fails closed |
| --- | --- | --- | --- |
| The bff to the manager (`StrataScanAs`, `StartStrataPrepareAs`) | `As` with `configure` (a `pai` member) | choose a model profile (whose `model` may name any path the instance account can read, as today), a build of its scan, a name, an instance profile, two switches | family and model from the manager's own scan; every path the child gets is the profile's file or the node's folder; texts judged before any job |
| The manager (root) to the child | the manager drops to `private-ai` before exec, env cleared | the child runs Strata's Python from the root-owned package, reading the GGUF headers a `pai` member placed (bounded readers, in Python, as `private-ai`); `private-ai` could try to plant a link where the manager (root) makes or removes the job folder | a child that answers nothing, too much, or a path outside the folder fails the job; nothing is written from it but the checked keys; the job folder's parent is root-owned and walked without following links, the folder is created exclusively and chowned through an `O_NOFOLLOW` descriptor, removed without following links; the whole process group is killed at the bound and before the folder goes |
| The child to the network | TLS to the hosts Strata pins, every file checked by SHA-256 | a hostile network can stall or corrupt a transfer | a hash mismatch stops the file (setup.py), the job fails |
| The run config back to the manager | none: it is `private-ai`'s output | `private-ai` (or a compromised engine running as it) could write any path into it | canonical path under `<ModelsDir>/strata/` or one of the given files, `writable_result_text`, S5's checks; else nothing written |

#### Slices (each test first, a fake `bin/strata` script under `<data root>/opt-strata/<backend>/` as S6's)

- **S8d1 the pure parts (pai-core).** The scan answer's type and parse (`builds`, roles, `missing`, `optional_missing`,
  `prepared`, `custom`, `problems`); the jsonl line parse (`step`, `progress`, `error`, `done`, anything else ignored, a
  line over the cap refused); the run config to Strata model profile keys (decision 7) with the path rule against a root
  and a given-files list; the install argv (decision 5) as one function. Done when: unit tests pin a scan of a Unsloth
  build with a missing optional reader, a `custom` build, the argv order with and without `--custom-label`, a run config
  shaped like the live Swift one (key left out) giving the eight keys, and a path outside the root refused.
- **S8d2 `StrataScanAs`** (built, 2949daf8). The spawn (the job's identity and environment, a bounded run, a capped
  answer), the job folder and its parent rule (decision 3), the refusals of decision 8, the client trait and both
  transports, PROTOCOL 19. Met: a fake `strata` answers its builds through D-Bus and the pipe; exit 5 is
  `strata-scan-nothing`; garbage is `strata-scan-failed`; the fake sees `HOME` and `XDG_STATE_HOME` in its job folder,
  `STRATA_INSTALL_DIR` the backend's folder (decision 3; the first form said the job folder) and no other variable but
  `PATH` and `STRATA_CONTROL_INSTALL`; two scans at once get two folders; a grandchild dies with the group; the folder is
  gone after every path. Tests run the child as themselves through a `cfg(test)`-only switch (`with_scan_as_self`);
  production always drops. Open: the sticky exemption has no pin in production mode (a root-owned 1777 component
  accepted, a foreign-owned one refused: needs a root-owned sticky folder the test user reaches, `/tmp`).
- **S8d2b the scan reads llama.cpp's pool** (decision 8, not met in S8d2; before S8d3). Done when: a scan of a llama.cpp
  model profile id whose `model` names the fake's file answers its builds; a Strata model profile id is
  `no-model-profile-named`.
- **S8d3 `StartStrataPrepareAs` and the job.** The second job kind in the shared list (`engine`, `phase` on the row), the
  refusals of decision 9, progress, the end of decision 7 writing the Strata model profile and the Shadow by the add's
  rule, PROTOCOL 20. The child is decision 5's direct call of setup.py (not `strata install`), in a `prepare-<random>`
  folder made by S8d2's `JobFolder` and `ensure_parent` under the same parent `/run/private-ai-strata-scan`, with
  `STRATA_INSTALL_DIR` the job folder itself; the run config is read only through a canonical path inside that folder
  and a bounded reader (1 MiB), and a `done` with exit 0 that names no run config, or one outside the folder, fails the
  job with nothing written. Depends on S7m4 and S7m6 (section (8)). Done when: a fake that prints steps, progress and `done` with a run config leaves a done row naming the new
  profile and Shadow; a run config naming `/etc/passwd` fails the job and writes nothing; a second start while either
  kind runs is `download-busy`.
- **S8d4 cancel and discard of a Strata job.** The process group stop with its bound; the discard of decision 6. Done
  when: a fake that sleeps and spawns a child is gone with its child within the bound and the row is `Cancelled`, and
  its job folder is gone; a discard removes the `.part` and `.part.chunks` files under `strata/` and a leftover
  `prepare-*` folder, and keeps a whole file and a link's target.
- **S8d5 the bff.** `GET /api/strata/scan?profile=<id>` and `POST /api/strata/prepare` (`{"profile", "build", "name",
  "mtp", "vision", "instanceProfile"?}`), the list's two new fields; the contract in `fe/briefs/api-contract.md`. Done
  when: the routes' tests show the refusals as keyed 4xx and a signed-out caller 401 without the manager asked.
- **S8d6 the web UI** (a designer's brief first): in a Strata instance profile, "Add model" lists the node's llama.cpp
  model profiles; choosing one shows the scan (the build, its files found, missing, the optional draft layer and picture
  reader as switches, what will be prepared and the space it needs against the free space), then Prepare; the job shows in
  the downloads list with its phase; at its end the Shadow appears. The model page gets "Prepare for Strata" (no instance
  profile).
- **S8d7 the real check on the node** (the user's go-ahead: about 40 GB written and about 5 GB fetched, no GPU): prepare
  the Unsloth UD-Q8_K_XL already in the node's models folder (or another GGUF the user names) after S3's packages are
  installed. It confirms what this design reads but has not run: that setup.py's CONTROL mode runs as `private-ai` with a
  job-private `HOME` and the packaged Terminal (no per-user engine component), that `--gguf-file` takes a file outside
  `--gguf-dir` (the picture reader in `mmprojs/`), and that the pack's tokenizer comes from the GGUF with no tokenizer
  download; and that nothing large lands in the job folder (`HOME` and `STRATA_INSTALL_DIR` sit on `/run`, a tmpfs:
  `tools/mtp_fetch.py` names no home or cache folder, read 2026-12-17, but setup.py's other steps are unchecked).
  Done when: the Strata model profile it writes renders (S5) a run config whose file arguments equal the live
  one's for the same build. A failure there sends the job to option B.
- **S8d8 the delete of the llama.cpp copy** (decision 12; after S8d3, before or with S8d6). Manager: the Strata-named rule
  in `DeleteModelProfileWithFilesAs` and the `kept` list, the shard-by-shard judgment; bff: `kept` in the delete's answer;
  web UI (in S8d6's brief): the offer on the prepare's done row. Done when: with a Strata model profile naming shard 2 and
  the picture reader, the delete of the llama.cpp profile with role `model` removes shard 1 only and answers the other two
  in `kept`; with a llama.cpp instance profile listing it, `model-profile-assigned` and nothing removed; a llama.cpp-only
  delete (no Strata pool) behaves as today.
- **SD107 the Shadow's name on the job row** (brief `fe/briefs/107-strata-web-polish.md` 107.13 to 107.16; ruled
  2026-12-17). (a) The prepare's Shadow takes the job's `name` by decision 7's name rule above. Names are unique per kind
  per engine for model profiles and per instance profile for Shadows (DATA-MODEL.md section 1), so the job's name, free
  in Strata's model pool, can still be taken in the instance profile: hence the `_cpNN` order, the one the add uses. The
  instance profile page lists a Shadow by its `name` row (the `display-name`), so before this a prepared Shadow showed
  there, and was served to clients, as its 8-hex id; showing the name on the done row is the same fix seen from the
  downloads list. (b) The row carries the name rather than the bff resolving it. Options: **A, one field on the job
  record** (`DownloadJob.shadow_name: Option<String>`, set by `succeed` with the profile and `shadow`; D-Bus
  `ListDownloads` row gains one trailing `s`, empty for none; the pipe row a `shadow_name` key, missing read as None;
  PROTOCOL 23 to 24; bff row `shadowName`, null for none): one write site, no extra call, but the name is the one at the
  job's end, so a rename afterwards leaves the row stale until the job list forgets it (rows live in memory only; the
  link goes by id, so it still lands on the right entry). **B, the bff resolves** `shadow` through the instance profile
  read it makes elsewhere: always the current name, but one more manager call per downloads poll while a done row is
  listed, a second permission path on a poll, and a race with an entry removed meanwhile. **A taken**: the brief already
  forbids the second read in the page for the same reasons, and a stale name on a transient row costs nothing. The D-Bus
  signature change needs no compatibility shim: the packages pin bff and manager to one version (playbook), and the bump
  is what a cross-version client asks first. (c) Existing Shadows named by their id: no start migration. The node's
  Strata pool holds one Shadow today, `[0da7b698/ff9d9a4a]`, named `swift-qwen4-35b-a3b-Q8_K_XL` by the import, not by a
  prepare (read 2026-12-17), so nothing on the node needs it; any other is renamed by the user through the entry save
  (step 34a, 789b6612). A migration would also rename what clients select (`model_name`) without being asked. Done when:
  a prepare with an instance profile writes the Shadow with `display-name` = the job's name and the row's `shadow_name`
  equal to it (manager `sd107_1`), the same through the pipe and D-Bus clients (`sd107_3`, `sd107_4`), no instance
  profile gives no name (`sd107_2`), a name already held in the profile gives `<name>_cp01` (one more manager test, the
  tester's to add), and the bff passes `shadowName` and answers null without a Shadow (`crates/bff/tests/strata_scan_prepare.rs`).

#### Decided (S8d, 2026-12-16)

1. **Disk**: after a prepare, offer to delete the llama.cpp copy (the user): decision 12, slice S8d8.
2. **Draft vocabulary**: `cjk`, Strata's default (the user): decision 5.
3. **Download source**: Hugging Face only (the coordinator): decision 5.
4. **Proxy**: none; the node reaches `huggingface.co` directly (the coordinator): decision 10.

### (8) The manager writes Strata's pools (S7m; designed 2026-12-16, built 2026-12-16 and 17: S7m1 29de1b26 to S7m6 b450bfd0)

The ask: the web UI briefs 98b to 98d (2e2a3343) and S8d3 need the manager to read and write Strata's server profiles,
model profile pool, instance profiles and Shadows ("configurations") with S5's checks, and `PLAN.md` puts it before
S8d3 and S9. Designed overnight on the coordinator's brief ("the simplest option consistent with llama.cpp's verbs");
the user reviews it.

**What stands** (read 2026-12-16 at 2e2a3343 plus the uncommitted S7b tree). S6c made `CreateServerProfile`,
`CreateInstanceProfile` (explicit id), `CreateInstance`, start, stop and remove Strata-aware: `server_profile_engine`
(Strata when only Strata's folder holds `server@<id>.ini`, `service.rs:9695`), `instance_engine` (Strata when Strata's
record holds the id, `pai_core::engine`), `read_pool_of(engine)` and `write_pool_in(engine)` (no render for Strata,
`service.rs:5416`). Everything else is llama.cpp's folder alone: `pool_text`, `read_models_pool`, `file_path` and
`config_file` (`service.rs:525`, `11138`: `models.ini` and `server@<id>.ini` resolve to `/etc/llama.cpp`), so a Strata
server profile cannot be read or saved through `ReadFile`/`WriteFileIf` today (98b's save would answer `Changed`, the
file missing in llama.cpp's folder); `ServerProfiles`, `InstanceProfiles`, `GetInstanceProfile`, `ProfileNames` list
llama.cpp's only; `create_instance_profile_named` and both copies pass `Engine::LlamaCpp` (`service.rs:4068`, `4495`,
`4525`); every model profile verb and every Shadow verb reads `/etc/llama.cpp`; and the draws of a model profile,
instance profile, Shadow and server profile id skip llama.cpp's files only (`draw_model_profile_id` 3320,
`draw_instance_profile_id` 4202, `draw_server_profile_id` 4031), so S4's "ids node-wide" holds for instance ids alone.
S5's checks exist and are pure (`strata_cfg.rs`: `check_model_key`/`value`, `check_shadow_key`/`value`,
`check_write_path`, `server_from_ini`, `check_one_model`).

#### The decisions

1. **The existing verbs serve both engines; no Strata copy of any verb.** Every verb that names an EXISTING object finds
   its engine from the folder that holds the id, as S6c does for instances and server profiles: `model_profile_engine(id)`
   (Strata when Strata's `models.ini` holds the section, any letter case, and llama.cpp's does not) and
   `instance_profile_engine(id)` (the same over `instance-profiles.ini`), beside `server_profile_engine` and
   `instance_engine`, all four in `pai-core` `engine.rs` so the bff and `pai-app` read the same rule. On a clash (only a
   hand edit can make one, decision 2) llama.cpp's folder wins, as `server_profile_engine` already decides, so no
   llama.cpp behaviour moves. **One exception, the server profile rename** (`SetServerProfileName`,
   `service.rs` `server_profile_home`): an id both folders hold is refused `ServerProfileExists`, nothing written
   (pinned by `s6c_25c`). It is a write that names no engine, so on a clash refusing is safer than renaming
   llama.cpp's file when the user meant Strata's (coordinator, 2026-12-18, DM3). Options weighed:

   | Option | Cost | Risk | Verdict |
   | --- | --- | --- | --- |
   | **A. Engine from the id's folder** (the existing method names, each verb dispatching on the lookup) | One lookup per verb, one `match` where the rules differ; no new method but the create | An older manager answers a Strata id with today's "not found" refusal: loud, nothing written | **Chosen** |
   | B. An `engine` argument on each verb | A new method name per verb and its `As` form (the pipe ignores an unknown JSON field, so a field would run a Strata call on llama.cpp's pool in an older manager): about twenty methods on two transports and the client trait | A caller naming the wrong engine for an id: one more refusal to define | Rejected: cost, and the id already says it |
   | C. New `Strata*` verbs | The same count as B, plus two code paths per rule | The two drift | Rejected |

   Only the verbs that CREATE from nothing need the engine named: a model profile with no source (below), and those
   already have it or take it from what they are made on (a server profile: `CreateServerProfile` `engine`, S6c; an
   instance profile: the engine of its server profile, or of its `from`; a Shadow: the engine of its instance profile,
   its `original` looked up in that engine's pool only; an instance: `CreateInstance` `engine`).
2. **Ids node-wide.** The four draws skip both engines' files: model profile, instance profile and Shadow ids skip every
   section of both `models.ini` and both `instance-profiles.ini` (any letter case, as today); a server profile id skips
   `server@<id>.ini` in both folders. One helper reads the four files under `writing`. Without it decision 1's lookup
   would be ambiguous for a fresh id. Ids drawn before this slice cannot clash (no Strata pool was ever written by the
   manager; the S8 import draws through the same helper).
3. **Files on the wire: the engine is a prefix of the served file name.** `ReadFile`, `WriteFile` and `WriteFileIf`
   take `strata/models.ini` and `strata/server@<id>.ini` (written and read), and `strata/instances.ini` and
   `strata/model-tags.ini` (read only, as llama.cpp's twins); the bare names stay llama.cpp's, byte for byte as today.
   `config_file` matches the prefix as a literal (no path is built from it; the id keeps `valid_instance_id`), so
   `strata/../x` is refused as every other name. An older manager answers `BadFileName`: loud, nothing written.
   Rejected: resolving a bare `server@<id>.ini` by the id's folder (it works for a server profile but not for
   `models.ini`, which has no id, so two rules for one verb), and a new `ReadEngineFile`/`WriteEngineFileIf` method pair
   (four new methods for what a name already carries).
4. **The checks a Strata file write runs** (one arm per engine in `check_and_write`, under `writing`, before a byte):
   - `strata/server@<id>.ini`: `keep_held_names` (the save never renames: the name verb does), then
     `strata_cfg::server_from_ini(text, installed backends)` (S5's keys and values, `strata-backend-unset`,
     `strata-backend-not-installed`: the create's rule, so a save cannot point a profile at a backend the node lacks), no
     address rule (a Strata server profile has no address, S6c). No render.
   - `strata/models.ini`: `keep_held_names`, then a new pure `strata_cfg::models_file(new, old)`: **the set of sections
     must equal the file's** (`strata-pool-sections`, no args: a save of the pool neither adds nor removes a profile;
     the create and delete verbs do, with their own rules), and in each section whose lines changed: every key
     `check_model_key`, every value `check_model_value`, and the generic value text rule the llama.cpp pool runs
     (control characters, comment markers: `model-profile-bad-text`, `comment-markers`); `expert-profile-save`
     through `check_write_path` against the node's models folder and the instances' state root
     (`paths::instance_state_dir()`; the render judges it again against the one instance's `state/<id>`, S5 decision 7).
     No llama.cpp file rule (`model-profile-model-not-listed`, projectors, download keys): Strata's files are paths the
     engine reads as `private-ai` (section (2), "Paths"); a missing `pack` or `native` is refused at the start
     (`strata-model-key-missing`), so an incomplete profile can be saved (98c.3). Then the prune of Strata's tags.
   - The answer (`Affected`): Strata has no render to compare (S6 decision 2; the inputs digest is S7's), so `running`
     lists the Strata instances whose unit is active and whose inputs the write touched: the server profile's for a
     server file, the instances serving an on Shadow of a changed section for the pool, the instances of the profile
     for an instance profile write. `notConverged` is always empty (no fit check for Strata).
5. **Model profile verbs.**
   - **Create: one new method, `CreateModelProfileInEngine` and its `As` form** `(engine, name, from, values)` answering
     the drawn id; `engine` `llama.cpp` runs today's `create_model_profile_named` unchanged, `strata` requires
     `known_engine` (`unknown-engine` otherwise, so on Windows too) and writes `[<id>]` with `display-name` into
     Strata's pool: `from`, when given, must be a Strata profile (`no-model-profile-named` naming it, as the brief's 422
     `field` `from`), its section cloned with its name dropped as llama.cpp's clone does; `values` judged by
     `check_model_key`/`value` (empty is allowed: 98.5's "empty profile"). The old `CreateModelProfileNamed` stays
     llama.cpp's. The S8d3 job calls the same internal write (`write_model_profile_in(Engine::Strata, ...)`).
   - **Rename** (`SetModelProfileName`), **tags** (`SetModelProfileTags`, into `/etc/strata/model-tags.ini`, a record
     per engine folder as "the engine is the directory" wants; the prune runs after every Strata pool write), **delete**
     (`DeleteModelProfile`): by the lookup, the same rules in Strata's files. Names are unique **per kind per engine**
     (the pool the verb writes; the rule S6c already applies to server profiles, `service.rs:3970`), not across engines
     (a user question below). The delete keeps llama.cpp's rule: refused `model-profile-assigned` while any Shadow of
     Strata's pool names it (user, 2026-12-15: no cascade; the page disables Delete meanwhile, 98c.7).
   - **Delete with files**: refused for a Strata profile, new keyed `strata-delete-files [profile]`, nothing removed;
     `LinkedFiles` answers no row for a Strata id, so the web UI never offers it. Why: Strata's files are the prepare
     job's, shared by every Strata profile of one build and stamped by Strata (section (7), decision 1), and shard 2 and
     the picture reader may still be named by a llama.cpp profile; removing them is not designed. S8d8's keep rule is
     the other direction (the llama.cpp delete keeps what a Strata profile names) and is unchanged. Consequence: after
     a plain delete of the last Strata profile of a build, its prepared files stay under `<ModelsDir>/strata/` with no
     profile naming them (no longer in S8d8's `kept` list); a cleanup of orphaned prepared files is a later design.
6. **Instance profile verbs.** `CreateInstanceProfileNamed` (fresh) takes the engine of its `server` by
   `server_profile_engine`, as the explicit-id create already does; both copies take the engine of `from`;
   `SetInstanceProfileServer` refuses a server profile of the other engine as `NoServerProfile` (cross-engine is
   structural: the lookup is in the profile's own folder), and skips llama.cpp's `judge_switch` address check for
   Strata (the Strata record always carries the address, S6c); `SetInstanceProfile` (an instance's profile) refuses a
   profile of another engine than the instance's as `NoInstanceProfile`; `DeleteInstanceProfile` reads the holder in
   the profile's own engine record. Reads: `InstanceProfiles` lists llama.cpp's then Strata's profiles (the reply shape
   unchanged: the engine of a row is its server profile's, which `ServerProfiles` gives), `GetInstanceProfile` answers
   from the profile's engine pool with that pool's text as its revision, `ServerProfiles` lists both folders with the
   `engine` its rows already carry, `ProfileNames` both folders.
7. **Shadow verbs** (the instance profile's engine decides; the bodies are today's with three Strata rules):
   - **Keys.** `AddInstanceProfileShadow`'s copied keys and `SetInstanceProfileModel`'s `values` go through a new pure
     `strata_cfg::entry_values`: each key `check_shadow_key` (`model-profile-unknown-key`: a model profile key sent to an
     entry gets this key, the llama.cpp `model-profile-stay-key` does not apply), each value `check_shadow_value`; the
     reserved `same-as` and `enabled` in `values` are refused `model-profile-stay-key` as for llama.cpp (the save never
     moves them); `display-name` stays the rename (S34a), judged as today. No device bound (Strata's server profile has
     no `Devices`). `split-engine` stays in S5's list (`off` only) for the S8 import and hand edits; the form never sends
     it (98d), and a page save drops a hand-written `split-engine = off`, which is the render's own default.
   - **Add while one is on: added switched off** (the brief's overnight decision, kept, and the rule lives in the
     manager): under `writing`, when the Strata profile already holds a Shadow without `enabled = false`, the new
     entry is written with `enabled = false`; with none on it is written on. This holds for `from` (an on or off
     source alike: the add decides), and for the S8d3 job, which calls the same add, so section (7) decision 7's
     "always off" becomes this rule. The reply of `AddInstanceProfileShadow` is unchanged (`(id, running)`: a new
     field would change the D-Bus signature); the bff reads the profile once after the add and answers `enabled` from
     the new row (98d.B1).
   - **Switching on while another is on: refused `strata-one-model`** (`SetInstanceProfileShadowEnabled`), under
     `writing`, nothing written; switching off and the same state again are as today. `strata-one-model` stays the
     start's backstop for a hand-edited pool (S6c). Rejected: switching the other off in the same write (the
     designer's "Serve this one", a later verb if the user wants it): a toggle that silently changes a second row.
   - **Remove** (`RemoveInstanceProfileModel`): as today in Strata's pool.
8. **Protocol 17 to 18**, once, with S7m2 (the first slice a client can tell apart: the `strata/` file names and the
   Strata rows of the reads). The bff and `pai` ship with the manager (playbook: skew needs a broken install), so no
   client branches on it; it is the `Version` answer for a cross-machine caller.
9. **Windows and macOS.** No `cfg` code: Strata is "not installed" there. `known_engine("strata")` is false (no version
   file), so every create answers `unknown-engine`; the lookups find nothing in an absent folder; but a plain
   `WriteFile("strata/...")` would create `%ProgramData%\strata\config\` under bare `%ProgramData%`, which lacks the
   MSI's protected DACL (playbook): so every `strata/` file write, on every OS, first requires
   `paths::strata_install_dir()` (`None` off Linux) and answers `not-on-this-os` (a keyed refusal, as S8d decision 9)
   with nothing created; reads of an absent file answer `None` as today. The SCM side is untouched: these verbs ask no
   service (`ScmService` already answers a `ServiceError` for Strata, S6c).

**What it keeps, moves, removes.** Keeps every llama.cpp verb, file name, reply shape and rule byte for byte (the
lookups fall to llama.cpp for every id it holds); keeps S5's checks as the only Strata rules, adding two pure wrappers
(`models_file`, `entry_values`) and two keys (`strata-pool-sections`, `strata-delete-files`); adds one method pair
(`CreateModelProfileInEngine[As]`), four file names, Strata's `model-tags.ini`, and the node-wide draws. Changes
section (7) decision 7 (the job's Shadow follows the add rule). Removes nothing.

**Trust boundaries.** None new: the same callers (`pai` with polkit `tune`/`configure`, the bff with `As` for a `pai`
member), the manager the only writer of `/etc/strata` (root, 0644 and 0640 as llama.cpp's), every key judged by
the closed lists before a byte. What a `pai` member can do that they could not before: write Strata profiles within
the lists, which is S5's stated exposure (a path the engine reads as `private-ai`; a write path only under the two
folders). Fails closed: an unknown key, a section added or removed by a save, a second Shadow switched on, a Strata
file name on a node without Strata, a delete with files: each refused with nothing written; a Strata id sent to an
older manager is "not found".

#### Slices (each test first, under the isolated data root, `<data root>/strata-config` as Strata's folder)

- **S7m1 the pure parts (pai-core).** `engine::model_profile_engine`, `instance_profile_engine` (the clash rule);
  `strata_cfg::models_file(new, old)` and `strata_cfg::entry_values(values)` with the two new keys in `checks::KEYS`
  and `cli.toml`. Done when: unit tests show a section added or removed is `strata-pool-sections`, a changed section
  with `ctx-size` is `model-profile-unknown-key`, `top-k = 99` is `not-whole-number-in-range`, an unchanged hand-edited
  section passes, `same-as` in entry values is `model-profile-stay-key`, `gpu` sent to `models_file` is refused, and an
  id in both folders reads as llama.cpp's.
- **S7m2 reads, names and draws (manager).** The node-wide draw helper for the four draws; `config_file` with the
  `strata/` names for reads; `InstanceProfiles`, `GetInstanceProfile`, `ServerProfiles`, `ProfileNames` over both
  folders; `not-on-this-os` for a `strata/` name where `strata_install_dir` is `None`; PROTOCOL 18. Done when: a drawn
  model profile id skips a section held only in Strata's pool (fake random source), a server profile id skips a
  Strata file; `ReadFile("strata/models.ini")` answers Strata's text and `ReadFile("models.ini")` llama.cpp's;
  `GetInstanceProfile` of a Strata profile answers Strata's pool as its revision; `ServerProfiles` lists a Strata row
  with `engine` `strata`; today's tests pass.
- **S7m3 the file writes.** `WriteFile`/`WriteFileIf` of `strata/server@<id>.ini` and `strata/models.ini` with
  decision 4's checks, the tags prune and the Strata `Affected`. Done when: a save of a Strata server profile with
  `Backend = cuda` and only hip installed is `strata-backend-not-installed`, nothing written; a pool save changing
  `temperature` lands and lists the running instance that serves an on Shadow of it (fake service `Active`); a save
  that drops a section is `strata-pool-sections`; a `WriteFileIf` with stale text is `Changed`; a `strata/` write in
  a test built with `strata_install_dir` returning `None` is `not-on-this-os` and creates no folder; one pipe and one
  bus test of a `strata/` name.
- **S7m4 the model profile verbs.** `CreateModelProfileInEngine[As]` (service, pipe, D-Bus, client trait); rename,
  tags, delete by the lookup; `strata-delete-files`; `LinkedFiles` empty for Strata. Done when: a create with `strata`
  writes `[<id>]` with `display-name` only in Strata's pool, with `from` a llama.cpp id is `no-model-profile-named`,
  with `strata` and no version file is `unknown-engine`; a rename and a tag set land in Strata's files; a delete of a
  Strata profile with a Shadow is `model-profile-assigned`, without one removes the section and prunes its tags;
  delete-with-files is `strata-delete-files`, nothing removed.
- **S7m5 the instance profile verbs.** Decision 6. Done when: `CreateInstanceProfileNamed` on a Strata server profile
  writes Strata's pool; a copy of a Strata profile lands in Strata's pool with fresh node-wide Shadow ids;
  `SetInstanceProfileServer` to a llama.cpp server profile is `NoServerProfile`; `SetInstanceProfile` of a llama.cpp
  instance to a Strata profile is `NoInstanceProfile`; deleting a Strata profile a Strata instance runs is
  `InstanceProfileInUse`.
- **S7m6 the Shadow verbs.** Decision 7. Done when: an add to a Strata profile with none on writes no `enabled` line,
  with one on writes `enabled = false`; switching a second on is `strata-one-model` with the pool unchanged; an entry
  save with `kv = int8` lands and with `ctx-size` is `model-profile-unknown-key`; an add of a llama.cpp original to a
  Strata profile is `no-model-profile-named`; a remove lands; llama.cpp's Shadow tests pass unchanged.
- Then the bff (98.B1 to 98.B3, 98c.B1, 98d.B1: `engine` on the model create calls the new method, the `strata/`
  names for Strata documents, the add's `enabled` read back) and the web UI (S7wc, S7wd). S7wa and S7wb need S7m2 and
  S7m3 (98b's save is a `strata/server@<id>.ini` write); S8d3 needs S7m4 and S7m6.

#### The designer's open points (98c, 98d), settled from Strata's source

Read in the installed Terminal 0.1.83 (`/opt/strata/hip/terminal/current`) and the engine's own `--help` text in its
binary (`/opt/strata/hip/engine/strata`, `BUILD.json` version 0.1.83, package `strata-hip` 0.2.33+pai1), 2026-12-16:

- **`native-dense-gguf`**: the engine's help: "native GDN/QSA/shared projections; repeat for each source model shard";
  setup.py (line 340): the dense GGUF is passed "as --native and --native-dense-gguf". Hint: "The GGUF the engine reads
  the model's dense (non-expert) projections from; usually the same file as Model file, set when the model's setup
  names it." The flag can repeat per shard, the key holds one path: a model needing two is not expressible in this
  milestone (the S8 import refuses it by name if met).
- **`kv`**: the engine's help: `fp16|int8` "int8 codes + fp16 scale per 64 values, half the VRAM; default fp16 until
  gate G-C accepts int8"; `q4_0` "half of int8's memory, slightly lower precision"; `k8v4` "816 B/cell (vs int8's
  1,056)". So 98d's "Absent: int8" and the hint's "int8 (the default)" are wrong for the framework: the render passes no
  `--kv` when unset, and the engine's own default applies (fp16 per its 0.1.83 help; Strata's launcher writes int8
  itself for a context above 8192, `strata_cli/launch/adopt.py:468`, which the framework does not run). Hint: "How the
  conversation memory is stored. fp16 takes the most; int8 half of fp16; k8v4 about three quarters of int8; q4_0 half
  of int8, slightly less precise. Empty = the engine's own default." Absent column: "engine's".
- **`replicas`**: `serve/server.py:9998`: "data-parallel replicas (opt-in): cut the "gpu" list into N equal groups and
  run one engine on each, requests spread over them"; setup.py 15955: "each replica holds its own copy of the model".
  Hint: "Run this many engines, each on an equal share of the GPUs listed above, with requests spread over them; each
  holds its own copy of the model. Empty = one engine."
- **Conversation cache**: the engine's help: `--conversation-cache-mib N` "RAM budget for parked conversations
  (default: sized from the free RAM, up to 8192; 0 = off)", `--conversation-cache-slots N` "at most N parked
  conversations (default 4)"; the server sizes it above 8 GiB on a machine with much RAM when no cache option is set
  (`serve/server.py:4190`). The brief's hint holds; add "0 turns it off." to the size and "default = 4." to the slots.
- **`split-engine` left out of the form**: agreed (decision 7): one value, nothing to choose; the key stays in S5's list.

### (9) Import of a `strata.conf` (S8; designed 2026-12-17, built 2026-12-17: S8a 5bb64f4f, S8b b0df7edb, S8c b6b4b1dc; run on this node at the S9 switch)

The ask (slice 8): `pai strata import <conf>` turns the conf of the hand-made Strata and the `PROFILE` run config it names
into a Strata server profile, model profile, instance profile with its one Shadow, and instance, so S9 (the switch, a
separate go-ahead) only starts it. User decisions it follows (2026-12-16, 2026-12-17): the instance takes a dynamic port
(the gateway routes the model names; nothing names 8580); no API key per Strata instance (the gateway holds keys); Strata's
model profiles in their own pool `/etc/strata/models.ini`.

**What exists** (read 2026-12-17). The live conf (`/opt/strata-hip/bin/strata.conf`, 0640 `pai`) holds, by key name
only: `HOST`, `PORT`, `ALLOWED_HOSTS`, `MODEL_NAME`, `LOG`, `ANSWER_ROOM`, `REASONING_CLOSE_RETRY`, `PROFILE`, `API_KEY`,
`ENV_STRATA_PLE_AUTO_RAM`. Its `PROFILE` run config holds the top-level keys of section (2)'s list plus `env`
(`STRATA_PLE_AUTO_RAM`) and **`api_key`**, so its values were not read for this design; its `args` are those of S5's
live-shaped fixture (`strata_cfg_tests.rs`, S5.35). How a conf becomes a run config: strata-framework
`installer/strata-start` (`read_conf`: `KEY=value`, `#` comments, one pair of matching quotes stripped, `~` expanded;
`from_profile`: the run config whole, a model key beside `PROFILE` refused; `service`: the conf's service keys over it,
`ENV_<NAME>` merged over the config's `env`). The two older confs (`/mnt/data/strata.conf`, `/mnt/data/strata-linux.conf`)
have no `PROFILE` and carry `EXTRA_ARGS` flags outside the lists (`--resident-budget-gib`, `--batch-mtp`, ...). The verbs
the import needs all exist (S6c, S7m): `CreateServerProfileNamed`, `ReadFile`/`WriteFileIf` of `strata/server@<id>.ini`,
`CreateModelProfileInEngine`, `CreateInstanceProfileNamed`, `AddInstanceProfileShadow`, `GetInstanceProfile`,
`SetInstanceProfileModel`, `CreateInstance` (`engine` `strata`, no host and port 0: `Bind = localhost`, a port drawn from
`EnginePorts`, 23620 to 23699, and `DynamicPort = true`, `service.rs` create), and their deletes.

#### The decisions

1. **Where it runs: `pai`, on the node, as the invoking user; the manager never reads the conf.** `pai` reads the conf and
   the run config with the user's own rights (a file they cannot read is `strata-import-read`, the path), maps them with
   one pure function, judges the result with S5's pure checks, and only then calls the manager's existing verbs, each
   `configure` (polkit, a `pai` member, one password prompt kept by `auth_self_keep`). Options: (a) **this**; (b) a new
   manager verb `ImportStrataConf(path)`: atomic under `writing`, but the manager (root) would open a path a client names,
   a confused deputy (any root-readable file's lines echoed back in refusals), and a protocol bump; (c) a bff route: no
   one-off migration needs a page. **(a)**: no new verb, no root read, no PROTOCOL change. Linux only; elsewhere
   `not-on-this-os`. Read only on the source: both files opened read-only, never written, renamed or removed; caps 64 KiB
   for the conf, `strata_prepare::RUN_CONFIG_CAP` (1 MiB) for the run config.
2. **The API key is never carried, never kept, never shown.** The parse drops `API_KEY` (conf) and `api_key` (run config)
   by name before anything else reads the line or the object, so no struct, refusal, output line or manager call can hold
   the value; the output says the key was not carried and that the gateway holds the keys. Every import refusal names a
   KEY or a FLAG, never a value of an unknown key (an unknown key may be a secret too); value refusals come only from
   S5's checks on keys known to hold no secret.
3. **Address: none carried.** `HOST`, `PORT`, `host`, `port` are dropped; the instance is created with no host and port 0,
   so its record gets `Bind = localhost`, a drawn port and `DynamicPort = true` (the user's decision); 8580 is outside
   `EnginePorts`, so no draw can take the live port. Clients reach the model through the gateway by its name.
4. **Names, ids, a name already taken.** The served name is `MODEL_NAME`, else the run config's `model_name`, else
   `strata` (strata-start's `service`), kept byte for byte so clients see the same model name through the gateway. It is
   the model profile's `display-name` (S5 decision 2 serves it), and also the name of the server profile, the instance
   profile and the instance's `Label`. Every id is drawn by the manager (node-wide, S7m decision 2). A name a kind already
   holds in Strata's pools is refused by the manager's own rule (`*-name-taken`), and the import then undoes what it made
   (decision 7): no merge into or reuse of an existing profile; a second run after deleting the first import's objects
   works. Recommended over "update the existing profile": a one-off migration, and an update would need a diff of every key.
5. **Paths stay where they are.** File keys may name any path the engine reads as `private-ai` (section (2) "Paths"); the
   import copies, moves and links nothing, and checks nothing beyond S5 (absolute, no control character; existence is the
   start's, `strata-model-key-missing` and the engine). It prints each file path outside the node's models folder, one
   line each, so S11's removal of strata-framework's package and folders knows what the profile still names. No `~`
   expansion: a `~` value fails S5's absolute rule (the service account's home is not the user's).
6. **The expert profile's learning, per instance (closes section (7) decision 11).** Options: (L1) the import writes
   `expert-profile-save = <state root>/<instance id>/...` into the model profile: needs the instance id before the model
   profile, and the model profile is shared by every Shadow, so a second instance serving it writes the same file;
   (L2) **a Shadow key `expert-profile-learn` (`on`, `off`; unset is off)**: the render, when on, passes
   `--expert-profile-save <state>/expert-profile.bin` (`RunInputs.state`, the instance's own `state/<id>`) in
   `expert-profile-save`'s place in `args`, and passes `<state>/expert-profile.bin` as `--expert-profile` when it is a
   regular file (`symlink_metadata`, no link followed), else the model profile's `expert-profile` as the seed. Per instance
   by construction, no path typed, `strata-write-path` not involved. **L2.** A model profile that also sets
   `expert-profile-save` with learning on is refused at the render, `strata-expert-profile-save-twice`. The import maps
   `--expert-profile-save` in the run config's `args` to `expert-profile-learn = on` and never writes
   `expert-profile-save`; the live learnt file stays the model's `expert-profile`, read as the first seed, never written again.
7. **Order of the calls, and undo.** After the pure parse and S5's checks pass: (1) `CreateServerProfileNamed(strata,
   name)`, then `ReadFile` and `WriteFileIf` of `strata/server@<id>.ini` with the server keys; (2)
   `CreateModelProfileInEngine(strata, name, "", model keys)`; (3) `CreateInstanceProfileNamed(name, server id)`;
   (4) `AddInstanceProfileShadow(profile, model id)` (the first Shadow, so on: S7m decision 7); (5) `GetInstanceProfile`
   for the revision, then `SetInstanceProfileModel` with the Shadow keys (only those: `same-as` and `enabled` never sent);
   (6) `CreateInstance(strata, profile, name, "", 0)`. The instance is not started and starts disabled (a new instance
   does). On a refusal or failure at step k, the import undoes steps k-1 to 1 in reverse (`RemoveInstance`,
   `DeleteInstanceProfile`, `DeleteModelProfile`, `DeleteServerProfile(strata, id)`), as AGENTS.md asks of a command
   ("must undo what it changed by itself"), prints the refusal and exits non-zero; an undo that fails prints the ids left.
   Not atomic against a concurrent client: the rejected option (b) of decision 1 was the price of atomicity.
8. **No conf without `PROFILE` in S8.** It is refused `strata-import-no-profile`; the live conf has one, and the older
   confs need flags outside the lists anyway. A conf-only mode (strata-start's `build`, a table of its keys) waits until
   the user asks for it.

**The mapping** (strata-start's merge first: the conf's service keys over the run config, `ENV_*` over `env`). Destination
`S` server profile `[Server]`, `M` model profile, `E` the Shadow; "dropped" keys are listed in the output with their reason.

| Source key | Goes to | Rule |
| --- | --- | --- |
| conf `API_KEY`, run `api_key` | dropped | decision 2 |
| conf `HOST`, `PORT`; run `host`, `port` | dropped | decision 3 |
| conf `LOG`; run `log` | dropped | the render sets the instance's engine log (section (3)) |
| conf `PROFILE` | read | absolute, a regular file, else `strata-import-profile` (the path) |
| conf `MODEL_NAME`; run `model_name` | M `display-name`, and the names | decision 4 |
| conf `ALLOWED_HOSTS`; run `allowed_hosts` | S `AllowedHosts` | comma list; the conf wins |
| conf `ANSWER_ROOM`; run `answer_room` | S `AnswerRoom` | `on`/`off`; `false` is `off`, `true` `on` |
| conf `REASONING_CLOSE_RETRY`; run `reasoning_close_retry` | S `ReasoningCloseRetry` | as above |
| conf `BACKEND`; run `backend` | S `Backend` | both set and different: `strata-import-backend`; S5 judges it installed |
| run `parallel` | S `Parallel` | |
| `ENV_STRATA_PLE_AUTO_RAM`; run `env.STRATA_PLE_AUTO_RAM` | E `ple-io` | `0` gives `direct` (the engine: "STRATA_PLE_AUTO_RAM=0 keeps the direct reads, --ple-io direct forces them", the 0.1.83 engine's own message); `1` nothing (its default policy); else `strata-import-env` (the name) |
| any other `ENV_*` or `env` member | refused | `strata-import-env` (the name): invariant 14, a needed variable becomes a typed key |
| run `exe` | M `shape` | `component:...` by `strata_prepare` `shape_of_exe`; a path `.../shapes/<shape>/engine/<package>/strata` gives `<shape>`, `.../engine/strata` gives `default`; else `strata-import-exe`; the render then runs the PACKAGED shape engine |
| run `cwd`, `lib_dirs`, `open_browser`, `gpus_asked` | dropped | the render derives them (S5 decision 4) |
| run `tokenizer`, `arch` | M `tokenizer`, `arch` | |
| run `gpu` (list) | E `gpu` | comma joined |
| run `layer_split`, `replicas`, `split_engine` | E `layer-split`, `replicas`, `split-engine` | S5 keeps `split-engine` to `off` |
| run `sampling.*`, `reasoning_effort` | M `temperature`, `top-p`, `top-k`, `min-p`, `presence-penalty`, `repetition-penalty`, `reasoning-effort` | S5 decision 3 reversed; another member: `strata-import-key` (`sampling.<name>`) |
| run `vision` | E `vision` (`gpu` when `vision.gpu` is true, else `cpu`), M `mmproj` (`vision.mmproj`) | `vision.model` must equal the `--native` value, else `strata-import-key` (`vision.model`); `exe`, `cpu_exe`, `max_tokens`, `threads` dropped, the render derives them |
| run `qwen4_mtp` | M `mtp` | as section (7) decision 7; with `--mtp` in `args` too: `strata-import-twice` (`mtp`) |
| run `args`: a flag of S5's `FLAGS`, `FLAGS_AFTER`, `FLAGS_LAST` with its value | M or E by S5's lists (the key is the flag without `--`) | a flag twice (`--native-dense-gguf` per shard): `strata-import-twice` (the flag) |
| `--mmap-experts` (bare) | E `mmap-experts = true` | |
| `--expert-profile-save <p>` | E `expert-profile-learn = on` | decision 6; the value is not carried |
| `--ple-io <v>` | E `ple-io` | with the env mapping too: `strata-import-twice` (`ple-io`) |
| `--vision` (bare) | dropped | the render adds it from E `vision`; without a `vision` object: `strata-import-key` (`--vision`) |
| run `user_args` | E `ram-gib` (nemochonk) | NM6: the person's own flags (`strata_control/user_args.py`, the same form as `args`); only `--ram-gib <n>` is known, any other flag in it `strata-import-flag`; the render writes the key back, so the round trip holds |
| `--ram-gib <n>` in `args` | E `ram-gib` | nemochonk only, in the branch that maps `--model`/`--ctx`; on other shapes `strata-import-flag`; `--vram-gib`/`--vram-gib1` stay `strata-import-flag` everywhere (serve's own sizing, never a key) |
| any other flag, or a value with no flag | refused | `strata-import-flag` (the flag, or the position) |
| a conf model key beside `PROFILE` (`PACK`, `GGUF`, `ENGINE`, `GPUS`, `EXTRA_ARGS`, ...) | refused | `strata-import-key` (the key), as strata-start |
| any other conf or run config key (`CORS_ORIGINS`, `before_load`, `mcp_servers`, `split_fallback`, ...) | refused | `strata-import-key` (the key) |

**The nemochonk shape's additions** (NM, "The shape engines" above; designed 2026-12-21; the core lists, the render
branch, the import branches and the manager's kpack export implemented and tested, NM1-NM3; NM5's first start run and
verified 2026-12-21; NM6, the RAM and conversation-cache keys, designed in "The shape engines", built in pai-core 2026-12-22 (NM6a-c), not started yet (NM6d); NM4, the web
UI, remains pending): the run config's `exe`
under `shapes/nemochonk/engine/` gives the shape `nemochonk` (the existing `shape_of_exe`, once `engine_file` names
`strata-nemochonk`). Two branches in the map: the args `--model`/`--ctx` map to `pack`/`max-context` when the shape is
nemochonk and are `strata-import-flag` on every other shape (option (b), recommended, taken and implemented; "The shape engines");
the run config keys `nemochonk_vision` (a path) and `nemochonk_vision_device` (`cpu`/`gpu`) map to M `mmproj` and E
`vision`, another device value `strata-import-key` (`nemochonk_vision_device`). `nemochonk_dmtp5` is refused for now
(`strata-import-key`, DMTP5 skipped, user 2026-12-21; mapping it to `mtp` is a later slice); a `vision` object on a
nemochonk config is already refused (its `vision.model` must equal a `native` nemochonk has none of). NM6 adds a third
branch: the run config's `user_args` (the person's own flags, `strata_control/user_args.py`) maps `--ram-gib <n>` to
E `ram-gib`, any other flag in it `strata-import-flag`, and in `args` the same flag maps on this shape alone (NM6,
"The shape engines"). No new refusal key.

**S5's lists gain two Shadow keys** (S8a): `ple-io` (`direct`, `mmap`, `ram`, `not-one-of`; flag `--ple-io`, in
`FLAGS_AFTER` after `--conversation-cache-slots`) and `expert-profile-learn` (`on`, `off`). New refusal keys, each in
`checks::KEYS` and `cli.toml`: `strata-import-read`, `strata-import-profile`, `strata-import-no-profile`,
`strata-import-key`, `strata-import-flag`, `strata-import-env`, `strata-import-exe`, `strata-import-twice`,
`strata-import-backend`, `strata-expert-profile-save-twice`.

**What it prints** (texts in `cli.toml`): one line per object made, with its name and id (server profile, model profile,
configuration, instance with its port, "not started"); one line per dropped key with its reason word; the API key line;
one line per file path outside the models folder; on failure the refusal, then what was undone or left.

**What it keeps, moves, removes.** Keeps every verb, file, reply and PROTOCOL as they are; adds a `pai` command, a pure
module `pai_core::strata_import`, two Shadow keys with one render rule, ten refusal keys, and the file
`state/<id>/expert-profile.bin` (written by the engine as `private-ai`). Removes nothing; the source files and the live
:8580 are untouched.

**Trust boundaries.**

| Boundary | Who authenticates whom | What the attacker on the outer side can do | Fails closed |
| --- | --- | --- | --- |
| The files to `pai` | none: `pai` reads with the invoking user's rights | whoever can write the run config (`private-ai`, its owner) can put any key in it | closed lists, program-running keys refused by name, value checks of S5; nothing written before the whole map passes |
| `pai` to the manager | polkit `configure` (a `pai` member), as every verb | send any of the same values by hand, as today | the manager judges every write again with S5's checks; no path is opened by root on a client's word |
| The key | | read it from `pai`'s output or a manager file | it is dropped at the parse; no output, refusal or call carries it |

#### Slices (each test first; pure parts under no data root, the e2e with a fake client)

- **S8a the two Shadow keys (pai-core `strata_cfg`).** Done when: `ple-io = ram` renders `--ple-io ram` after
  `--conversation-cache-slots`, `ple-io = fast` is `not-one-of`; `expert-profile-learn = on` renders
  `--expert-profile-save <state>/expert-profile.bin` and keeps the model's `--expert-profile` while the state file is
  missing, passes the state file as `--expert-profile` once it is a regular file, and a link there is not followed (the
  seed stays); learning on with a model `expert-profile-save` is `strata-expert-profile-save-twice`; S5's golden test passes.
- **S8b the map (pai-core `strata_import`, pure: conf text and run config text in, the three key lists, the name and the
  dropped list out).** Done when: a fixture with the live conf's ten keys (`API_KEY` a sentinel) and a run config with the
  live key names and S5.35's args (`api_key` the sentinel, `env.STRATA_PLE_AUTO_RAM = "0"`) maps to the expected keys,
  `expert-profile-learn = on` and `ple-io = direct`, and the sentinel is in no field; S5's `render_run` of the result equals
  the fixture run config with `api_key`, `env`, `host`, `port`, `log`, `exe`, `cwd`, `lib_dirs` set aside,
  `--expert-profile-save`'s value aside, and `--ple-io direct` the one flag added (it replaces `env`); one test per refusal of the table (`CORS_ORIGINS`, `mcp_servers`,
  `--resident-budget-gib`, a repeated flag, `ENV_STRATA_FOO`, `PACK` beside `PROFILE`, no `PROFILE`, a different
  `BACKEND`, a path `exe` with no `shapes/` or `engine/`), each naming the key and never a value.
- **S8c `pai strata import <conf>` (pai-app, pai-cli).** Done when: with a fake manager client, the calls come in decision
  7's order with the expected arguments, `CreateInstance` with host `""` and port 0; no call argument and no output line
  holds the sentinel; a refusal at step 4 deletes the model profile and the server profile, in that order, and exits
  non-zero; the two source files' bytes and mtimes are unchanged; an unreadable conf is `strata-import-read`; the Windows
  build type-checks with `not-on-this-os`.
- On the node (after S8c, the user's go-ahead: it writes `/etc/strata` through the manager): `pai strata import
  /opt/strata-hip/bin/strata.conf`, then the configuration page shows the instance stopped on a port of 23620 to 23699.
  S9 starts it.

### (10) The launched address of a Strata instance (13c follow-up, brief 105.15; designed 2026-12-17, built in slices SA1 and SA2)

**The gap.** `strata_backends` (`crates/manager/src/manager/gateway.rs`) answers a Strata row's address from Strata's
`instances.ini` alone: a `Bind` or `Port` save on a running Strata instance moves the record at once, so the gateway
routes the instance's model to an address no engine listens on yet, the probe marks the row down and requests get 503
`model_unavailable` until the restart: the 13f bug, on the second engine. Strata's launch (`strata_instance_launch`,
`crates/manager/src/manager.rs`) writes no `applied` record, so the 13f rule has nothing to read.

**What the web UI does today (read 2026-12-17), for both engines.** The 13f rule lives in the gateway's read only.
`GET /api/instances` and the instance page answer the record's address for every row (`urls` and `port` from
`Manager::instances()` over the section, `instance_row`), llama.cpp's included; the fe reads no `pendingRestart` and
has no "pending address" words. What keeps the page honest is the save path: a Bind or Port save on a running instance
asks "Save and restart" (`instance-bind-restart-question`, `fe/src/InstanceAddress.tsx`), and a Strata save answers the
instance `running` when its address moved and its unit is Active (`affected_of_record`), so the page restarts it as it
restarts a llama.cpp one. The page shows the new address before the restart only where the restart was not sent (a head
action in flight: `instance-bind-saved-restart`), the same for both engines. So 105.15 needs the manager only; the bff
and the web UI need no change for it.

**The decision: Strata's launch writes the same `applied` file, and the gateway's Strata rows read it.**

1. **Who writes, where, when.** `strata_instance_launch`, run by `strata@<id>.service` as `private-ai` (`run-instance
   strata <id>`), after the render `run@<id>.json` is written and before the `Command` is returned for the exec, writes
   `applied` in the instance's state folder, `paths::instance_state_dir()/<id>/applied`
   (`/var/lib/private-ai/.local/share/private-ai/state/<id>/applied`): the folder the launch already creates for
   `strata.log`, the same account and root as a llama.cpp instance's `applied` (ids are node-wide, S4, so the two
   engines never share a folder). Same three lines as 13f: line 1 the digest of the launch's inputs (lowercase hex,
   `strata_cfg::inputs_digest`, SD1; SA1 first wrote the render's SHA-256, the drift read below says why it changed),
   line 2 the `host` the launch passes as `--host` (`bind::resolve`'s first address of the choice, the wildcard for
   `all`), line 3 the `port` it passes as `--port` (the record's `Port`). A Dynamic port needs nothing more: the manager
   draws it at the save into the record's `Port` (`set_instance_bind`, `dynamic_draw`), and the launch passes that port,
   so line 3 is the drawn one.
2. **Fail-soft.** A write that fails is one stderr line in the unit's journal, a new key
   `manager-strata-applied-failed` (`cannot write the record of the address Strata instance {0} listens on: {1}`;
   llama.cpp's `manager-applied-failed` speaks of "the pair", which Strata has not), and the launch goes on: a node where
   `private-ai` cannot write its own state folder has nothing the gateway can route better, which is no reason to refuse
   the start. The write never precedes a refused launch: a refused render writes no record.
3. **The gateway's read.** `strata_backends`, per row: when the unit's state is `Active` and
   `Manager::launched_address(id)` (`gateway.rs`, 13f's reader: lines 2 and 3, the port parsed before the host is resolved, an
   unspecified host the loopback of its family) answers, the row's address is that one; otherwise the record's, as
   today. A stopped, starting or failed row keeps the record's address (it listens nowhere). The gate is the unit state
   alone, not 13f's `pending_restart`: Strata has no pair drift (`pending_restart` is false on its rows), and while the
   unit is Active the launched address is the one the engine bound, equal to the record's when nothing moved.
   Options for the gate: (a) **Active alone (chosen)**: one condition, no new drift rule; (b) a Strata "address moved"
   compare (record resolved against `applied`): the same answer with one more read and one more rule; (c) a Strata
   `pending_restart` from the address lines: would also light the row's `pendingRestart`, which the web UI does not read,
   and the drift read built later (SD) measures the inputs, not the address.
4. **The removal.** `remove_instance` deletes `applied_file(id)` for a Strata instance too (today only in the llama.cpp
   branch, `service.rs` "The whole pair"), so no stale record outlives its instance.
5. **What does not change.** The bff, the web UI, `pai`, the observer (it reads the unit's journal, not the address),
   the record, the units, the packages (the launch is `pai-manager`'s, in `-core`: it lands at the framework's deploy
   and takes effect at each Strata instance's next start; one started before has no `applied` and keeps the record's
   address, as today, until its restart), no PROTOCOL bump (no verb, no wire field). The live hand-made Strata on :8580
   is outside the manager and has no row; after S9 the gateway reaches the imported instance on its drawn port.

**Trust and failure.** No boundary moves: the file is written by the instance's own account in its own 0750 state
folder and read by the manager (root) for that instance's gateway row only, exactly as 13f's. A tampered file can
misroute only that row, to an address `private-ai` could already serve. Hardening, for both engines (built with SA2,
`read_applied`): the manager opens `applied` with `O_NOFOLLOW`, so a link planted by `private-ai` cannot make root read
a file that account cannot; the port line is parsed before any resolve. Since SD1 the digest read (`applied_digest`)
goes through `read_applied` too, for both engines: a linked `applied` reads as no record, so `pending_restart` answers
true for it (llama.cpp's rule for a missing record) and `pair_moved` false.

Accepted limits (reviewer, 2026-12-17): a failed write leaves the previous launch's `applied` in place, so the gateway
may route the old address until the next launch that writes; `O_NOFOLLOW` guards the last path component only (the
folders above it are the 0750 state root of the same account).

#### The drift read of a Strata row (SD; designed 2026-12-17, built in SD1 to SD3, de628eca)

The ask: a Strata row reads `pendingRestart` true when what a start would run is not what the running engine started
with (the tester's red pin `sd1_a_strata_row_reads_pending_restart_when_its_inputs_moved`, a Shadow `prefill` moved
after the launch). Today `pending_restart` false is set on every Strata row (section (3) decision 1).

1. **What is compared: a digest of the launch's inputs, not of the render.** `render_run` reads the file system: with
   `expert-profile-learn = on` it seeds from `state/<id>/expert-profile.bin` once that is a regular file, and the engine
   writes that file at quit and every 10 minutes between requests. A render digest would therefore move on its own the
   first time the engine saves, and the row would read pending restart with nothing changed (and again if the file is
   deleted). Options: (a) **a digest of the gathered inputs (chosen)**: a pure `pai_core::strata_cfg::inputs_digest(&RunInputs)`,
   SHA-256 over a length-prefixed encoding of the server profile's keys, the model profile's and the Shadow's key maps
   (`BTreeMap`, so key order is fixed; no JSON object, whose order differs per build), the original model profile id, the
   resolved host, the port, the models folder and the backend; no file is read, so the learnt file never enters. An
   engine upgrade is not drift, as for llama.cpp. (b) the render digest with the seed masked: a second render mode for
   one key, and the next file-system read the render gains is a new false drift. (c) the render digest, the false
   drift accepted: a "Pending restart" and a restart offer that lie once per learning instance. The launch writes
   (a) as line 1 of `applied` (SA1's render digest replaced, lines 2 and 3 unchanged).
2. **How the read gets it.** One function both paths call, so they cannot diverge: `strata_gather(id)` then the
   host resolved once over the manager's `interfaces` (the launch resolves over `bind::machine_interfaces` after its
   wait; the read never waits), then `inputs_digest`. Every gather miss answers **no drift** (false): `not-on-this-os`
   (no install folder), a record section, instance profile, Shadow or server profile that does not read, a backend not
   installed, a `Bind` that resolves to no address now. A row the manager cannot judge says nothing; the start's own
   judge (`strata_judge_start`) and the failure read name the refusal. A value S5's checks would refuse is not judged by
   the read: its digest differs, the row reads pending, and the restart then refuses with the check's text.
3. **No `applied`, or SA1's one-line or render-digest file: pending true, as llama.cpp's rule.** llama.cpp's
   `pending_restart` answers true for a readable pair with no record (`(None, Some)`), so an instance running from an
   older install reads pending until its next start; the row reads it only while the unit is Active (decision PR, in
   "Convergence"), so a never-started or stopped instance reads none. Strata follows it for one rule across the
   page. The deploy of SD1 makes every Strata instance started under SA1 read pending once, until its restart. On this
   node, after SD2 deploys, `strata@0f902a3d` (the gateway's :8580 backend, started 2026-12-17 before SA1 was deployed,
   so it has no `applied`) reads pending restart until its next start.
4. **Where it is exposed: the Strata rows of `Manager::instances()` only**, through `strata_pending_restart(id)`.
   `Manager::pending_restart(id)` stays llama.cpp's: its callers (the gateway's llama.cpp loop, `drift_running`, the
   llama.cpp rows) are llama.cpp paths, and an engine lookup there would add a record read per call for nothing.
5. **`Affected.running` of a Strata write (SD3, built de628eca): the drift read with a record required, Active.**
   The pool and server profile writes answer `strata_running_touched`, which lists a Strata instance only when its unit
   is Active, its `applied` is present and its digest differs from the inputs' digest now (`strata_inputs_now`, the
   one function the row read shares); llama.cpp's `pair_moved` rule, an instance that never recorded applied nothing,
   so no write moved it. The earlier text-diff and Shadow heuristic is gone: a write the engine never sees (a `Tags` or
   a comment) offers no restart. The address write keeps "address keys moved and Active" (`affected_of_record`): the
   same answer, since the host and port are inputs of the digest. The gateway's address rule does not change: Active alone (item 3 above), since the
   launched address is right whether or not the inputs moved.
6. **Cost.** Per Strata row and `instances()` call: the files `strata_gather` reads (Strata's record, its instance
   profile pool, its model pool, one `server@<id>.ini`, `manager.ini`, the install folder's listing) and one SHA-256 of
   a few KiB; no process, no service manager, no network (an interface name resolves over the list the call already
   read). A node runs a few Strata instances and the page polls the list (`crates/bff/src/lib.rs` `instances`): no bound or cache is needed.
   If rows grow, the call reads Strata's record and pools once and passes them in.

Slices (each test first): **SD1** `inputs_digest` (pure, pai-core: a moved Shadow key, a moved port, a reordered map
gives the same digest, a value with a newline cannot collide with two keys) and the launch writing it as line 1; **SD2**
`strata_pending_restart` on the Strata rows (the red pin; no `applied` reads true; a learnt `expert-profile.bin`
appearing after the launch reads false; a missing backend reads false); **SD3** `Affected.running` of Strata's writes
from the drift read (a Tags-only pool save offers no restart; a Shadow `prefill` save of an Active instance does; a
stopped one does not).

#### Slices (each test first, under the isolated data root)

- **SA1, the launch writes the record** (`strata_instance_launch`; a writer beside `service::write_applied`, the two
  sharing the three-line format). Done when: `strata_launch_e2e`'s launch leaves `state/<id>/applied` with three
  lines, line 1 the SHA-256 of `run@<id>.json`'s bytes, lines 2 and 3 equal to the argv's `--host` and `--port`; a
  `Bind = all` record writes the wildcard on line 2; an `applied` that cannot be written (a directory in its place) still
  returns the launch `Command`; a refused launch (e.g. `strata-one-address`) writes no `applied`; removing a stopped
  Strata instance removes its `applied`.
- **SA2, the gateway reads it** (`strata_backends`; may run beside SA1, its tests seed `applied` by hand). Done when, in
  `s7a_gateway_strata.rs`: an Active Strata row whose `applied` names another port answers that address; a wildcard host
  answers the loopback on it; the same row stopped answers the record's address; an Active row with no `applied`, a
  one-line one, or a non-numeric port line answers the record's address; the doc sentence "Strata rows do not use the
  13f applied-address rule yet" goes. With it, optionally, the `O_NOFOLLOW` read for both engines: an `applied` that is
  a symbolic link answers the record's address.

### (11) Brief 109 decisions: a Strata entry's model facts and card numbers (designed 2026-12-18, built 2026-12-18: SG1 5afdc1ec, SG2 2b924a35)

Brief 109 (`fe/briefs/109-strata-gpu-split.md`, user 2026-12-17) turns a Strata Shadow's `gpu`, `layer-split` and
`expert-cache` into checkboxes and sliders. The page needs two things the backend does not give today; the user asked us
to decide (2026-12-17, away). Read 2026-12-18: the manager (`service.rs` `Manager::model_info`), the bff route
(`model_profiles.rs` `model_info`, a relay), the fe (`InstanceProfileModelEntry.tsx` `readAll`: a Shadow already asks the
facts of its original, `shadowOf.id`), Strata 0.1.83 (`/opt/strata/hip/terminal/0.1.83/`, the engine's usage text read
with `strings` from `/opt/strata/hip/engine/strata`), llama.cpp's `ggml-cuda.cu` (the clone `xtask configure` recorded),
and this node's real Strata model profile `5e1a6831` (its `native` header only).

**Decision 1: the facts of a Strata model profile come from the existing `ModelInfo` verb, widened to Strata's pool.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. `ModelInfo`/`ModelInfoAs` looks the id up in llama.cpp's pool pair, then in Strata's `models.ini`; a Strata section's file is its `native`** | one branch in `Manager::model_info` choosing the path; the read of the header, the shard cap, the reasons and the tensor list are the existing code; no bff or client change, the route and the reply shape unchanged | none new: the same gate (`authorize_quietly`, `control`), the same reader, the same reasons | **Chosen** |
| B. A new verb `StrataModelInfoAs` and route | a pipe arm, a bus method, the client trait, a bff route, an fe read: five places for the same reply | two paths that can drift | Rejected: ids are unique across engines (section (1), "Rules that become node-wide"), so the verb finds the engine from the pool that holds the id, as every verb on an existing profile does |

- **Lookup.** llama.cpp's `models.ini`, then `models.ini.disabled` (as today), then `engine_dir(Engine::Strata)/models.ini`.
  No `[*]` cascade and no fetch keys on the Strata side (Strata's render reads the section's own keys only,
  `strata_cfg::render_run`). A Shadow id is not a section of `models.ini` (Shadows live in `instance-profiles.ini`), so
  it answers `no-model-profile-named`, as today; the page asks the original.
- **The file is `native`**, the header Strata itself reads (`--native`, `strata_cfg` `FLAGS`; required by the render).
  Its value is used only when absolute: a relative one is `model-info-unreadable` naming the value, with no file opened
  (Strata would resolve it against the Terminal's folder, which the manager does not guess; the scan already refuses a
  relative path, `strata_scan.rs` `strata-model-path-bad`). No `native` key, or a blank one: a new keyed reason
  `model-info-no-native` with `[profile]` (`model-profile-no-model`'s text names a `model` path, wrong for Strata), its
  text in `cli.toml`. A missing file is `model-info-missing`, a non-file or a header the reader refuses
  `model-info-unreadable`, a shard set past `MAX_MODEL_SHARDS` the same, all as for llama.cpp. Every outcome but an
  unknown id is a success with `info` null and a `reason`, as today.
- **The layer count L the page uses is `blockCount - mtpHeads`.** The engine treats `<arch>.nextn_predict_layers` as
  layers inside `block_count` that are not trunk layers (its usage text: "qwen35moe.nextn_predict_layers is not smaller
  than qwen35moe.block_count", the same for `hy_v4_flash`), and a split boundary must stay below the last trunk layer
  ("--layer-split: layer %lld is past the last (%lld)"). Checked on this node, read-only, header only:
  `5e1a6831`'s `native` (`trunk40.gguf`) has `general.architecture = qwen4exp`, `qwen4exp.block_count = 40`, no
  `nextn_predict_layers` key, tensors `blk.0` to `blk.39` and no `nextn` tensor (the MTP head is the separate `mtp`
  file), so L = 40 either way here; the subtraction matters only for a native that carries its MTP layers. The
  manager sends both counts (it already does, M36a); the page subtracts. Not checked: the Swift 27B model of the brief's
  question 3 (no such Strata model profile on this node).
- **Experts per layer: `expertCount`**, the header's `<arch>.expert_count` (256 here), already in the reply. The expert
  cache counts blobs over the whole model ("--expert-cache N: keep N expert blobs resident in VRAM ... DEFAULT 0";
  per-layer slots are the separate opt-in `--expert-cache-per-layer`), so the slider's max is L x `expertCount` (10240
  here), which turns the brief's "inferred" into read in the engine's usage text. `moe` false or `expertCount` 0: no
  slider (SG109.13).
- **Security.** The trust boundary is the one `ModelInfo` already crosses: a `pai` member (or the bff vouching for one)
  asks the manager, which runs as root, to read the header of a path a `pai` member wrote. What the reply carries is
  counts, tensor names and sizes, and a reason naming the path the caller wrote; never the file's bytes or the reader's
  text. A member can tell "missing" from "unreadable" for any absolute path, as with llama.cpp's `model` since L1:
  accepted then, nothing new. Fails closed: unknown id refused, relative path not resolved, reader errors become a
  reason. Note for step 14 (the manager without root): `/var/lib/strata` is `0750 private-ai` on this node, so a
  non-root manager reads a Strata `native` only if its account can enter that folder, the same question as llama.cpp's
  models folder.
- **PROTOCOL 24 to 25**: no reply changes its shape, but `ModelInfo` answers facts for an id that version 24 refused
  (`no-model-profile-named`); bumped for the record, as 18 was for the Strata reads. No client asks the version first:
  an older manager's refusal is the page's "no facts" state (SG109.9, SG109.13).

**Decision 2: Strata's card N is the node's `ROCm<N>` (hip) or `CUDA<N>` (cuda) of the probe, with one guard on cuda.**

- **hip, the same number.** Strata's `gpu` on hip becomes `HIP_VISIBLE_DEVICES` for the engine (`serve/server.py`
  `child_env` and `hip_visible`: "numbered as HIP numbers them"; "On Linux setup's KFD order is HIP's order"). pai renders
  `gpu` as the run config's `gpu` and sets none of `hip_ordinal`, `gpu_roles`, `env`, `HIP_VISIBLE_DEVICES` or
  `ROCR_VISIBLE_DEVICES` (`strata_cfg.rs`; no unit or launch of either engine sets them, grep of `crates/` and
  `xtask/src/`). llama.cpp names its devices `ROCm<i>` with i the HIP runtime ordinal
  (`ggml-cuda.cu`: `dev_ctx->name = GGML_CUDA_NAME + std::to_string(i)`, one device per physical one unless
  `GGML_CUDA_DEVICES` is set). Both are the HIP runtime's ordinal in an environment that filters nothing, so they are the
  same card. Checked on this node 2026-12-18: the KFD topology's GPU nodes are 1 (`location_id` 0x300, bus 03, R9700),
  2 (0x700, bus 07, R9700), 3 (0x8000, bus 80, the integrated Radeon, gfx 10.3.6); `llama-server --list-devices` lists
  `ROCm0` R9700, `ROCm1` R9700, `ROCm2` AMD Radeon Graphics, the same order. Not checkable here without starting Strata
  on a card: which of the two identical R9700s each side calls 0 (same ordinal source, so the same card; not run).
- **cuda, the same number only when it cannot matter.** Strata numbers NVIDIA cards by PCI bus: it sets
  `CUDA_DEVICE_ORDER=PCI_BUS_ID` and `CUDA_VISIBLE_DEVICES` (`child_env`; the engine's `--gpu` usage: "nvidia-smi/PCI
  indices"). llama.cpp's `CUDA<i>` is the CUDA runtime ordinal in its own environment, where nothing sets
  `CUDA_DEVICE_ORDER`, whose default is `FASTEST_FIRST`
  ([CUDA environment variables](https://docs.nvidia.com/cuda/cuda-programming-guide/05-appendices/environment-variables.html)).
  On a node whose NVIDIA cards differ the two numberings can differ. Options: (a) map by number and accept a wrong label
  on mixed NVIDIA nodes; (b) set `CUDA_DEVICE_ORDER=PCI_BUS_ID` for llama.cpp's probe and instances: renumbers every
  existing `CUDA<i>` a llama.cpp profile names on such a node, a silent move of running placements; (c) **map by number,
  and when the backend is cuda and the probe's CUDA rows do not all carry the same product name, draw the rows as
  "Card N" with no name and no memory line** (chosen): identical cards cannot be told apart by either order, so the label
  is right whenever it is shown. No NVIDIA node runs Strata today (this node is AMD); a later probe of PCI ids can lift
  the guard.
- **Which list.** The rows come from the probe the page already reads (`GET /api/node/devices`, the manager's
  `--list-devices`), filtered to the backend's prefix (`ROCm` for hip, `CUDA` for cuda), the number N the suffix of the
  id, the label "Card N" then the probe's name and memory. No new read, no Strata probe: the package ships no
  `strata-device` beside the engine (`/opt/strata/hip/engine/`), and a second enumeration would cost a cold start for
  the same ordinals. A probe with no row of the backend (no llama.cpp HIP or CUDA runtime installed): no checkbox rows;
  the field falls back to the number list it is today (the designer words it), so a node with Strata but without
  llama.cpp's runtime still saves `gpu`.
- **For the designer, from the same reading.** (i) Strata's hip engine 0.1.83 is built for gfx1030 to gfx1201
  (`/opt/strata/hip/engine/BUILD.json` `archs`), not gfx1036: on this node `ROCm2`, the integrated Radeon, is listed and
  a start on it fails; the probe gives no architecture, so the page cannot hide it (not filtered in this design). (ii)
  Unset `gpu` on this node runs on HIP device 0: the "first card that can run it" pick asks `strata-device`, which the
  package does not ship (`hip_auto_devices` returns None without it), so `strata-entry-gpu-default`'s "the first one that
  can run it" is device 0 here.

**Slices** (each test first):

- **SG1 (manager, pai-manager; before the fe slice that pins sliders on real facts, after nothing).** `model_info` finds a
  Strata model profile in `<data root>/strata-config/models.ini` and reads its `native`. Done when, in
  `service_tests.rs` beside the L1 tests, with a fixture GGUF written by the existing test writer: a Strata section whose
  `native` is that file answers `model` = the path, `info` with its `block_count`, `expert_count`, `moe` and `mtp_heads`;
  a section with no `native` answers reason `model-info-no-native` `[id]`; a relative `native` answers
  `model-info-unreadable` naming the value (a relative file of that name present in the test's cwd is not read); a
  missing `native` answers `model-info-missing`; a directory answers `model-info-unreadable`; an id in neither engine's
  pool is `no-model-profile-named`; a llama.cpp id still answers from llama.cpp's pool (unchanged L1 tests); a caller
  outside `pai` is refused before any file is read (as L1's gate test); `PROTOCOL` is 25 (`pipe_tests.rs`). The key
  `model-info-no-native` is in `cli.toml` (`strings_lint`). No bff or client test changes: the reply shape is the same.
- **SG2 (fe, brief 109; may land before SG1, its tests stub the facts).** L = `blockCount - mtpHeads`; the expert cache
  max = L x `expertCount`; the rows from the probe by prefix and suffix; the cuda name guard of decision 2 (a cuda probe
  with two different names draws "Card 0" and "Card 1" with no name; two equal names draw the names); no row of the
  backend falls back to the number field. The brief's SG109 criteria otherwise.

### (12) Strata on Windows (S10; designed 2026-12-23; S10a to S10e built and green in one Windows CI run, 51236592484; S10f, our MSI, waits for the user)

**Upstream, read 2026-12-23.** Strata runs natively on Windows 10 and 11 x86-64; it does not need WSL.

| Question | Answer | Source |
| --- | --- | --- |
| Builds published | Release v0.2.38: an app installer, the Terminal ("Control") as `strata-control-0.1.90-windows-x86_64.zip`, and the engines the release's signed feed names, CUDA (`cuda12`, `cuda13`), HIP (`rdna2`, `rdna3`, `rx9070`, `strixpoint`) and SYCL, one package per card family. The main engine there is 0.1.84, the same version the feed names for Linux; Hy4, Inkling, NemoChonk and q4_lite have CUDA and HIP packages of their own | [the release](https://github.com/Niko1221/Strata/releases/tag/v0.2.38), its `strata-feed.json`; `docs/INSTALL.md`, `docs/AMD_HIP.md` |
| What builds them | Visual Studio 2022 Build Tools with AMD's TheRock wheels (`terminal/tools/hip/build_windows.bat`) or CUDA (`tools/packaging/build_cuda_windows.py`), on the owner's PC (the `rdna2` package's `BUILD.json`). Upstream's Windows CI runs the CPU preset and the Python tests, no GPU | the same files; `.github/workflows/check.yml` |
| Layout | Terminal zip: `python\python.exe` (a private CPython), `strata.py`, `serve\`, `bin\strata.cmd`. Engine archive, flat: `strata.exe`, `strata-vision.exe`, `strata-vision-hip.exe`, the HIP runtime, `rocm\bin\`, `rocm\.kpack\`, `licenses\`, and `BUILD.json` whose `lib_dirs` (`rocm/bin`) must be on the engine's `PATH` | the archives' own file lists (Terminal 0.1.90, `hip-rdna2` 0.1.84) |
| Installed where | Per user, `%LOCALAPPDATA%\Strata\{terminal,components}`, no administrator rights; `terminal\current` is a junction | `install.ps1` of the release; `docs/INSTALL.md` |
| Stop | No SIGTERM. Ctrl+C, Ctrl+Break and the console's close stop it cleanly. Strata's own background host does it another way: it starts `python.exe -m serve.server ... --owner-fd 0` with a pipe as standard input and closes the pipe; the server then drains and ends its engine | `docs/CLOSING.md`; `terminal/serve/owner_guard.py`; `terminal/strata_control/runtime.py` `_launch` |
| Orphans | The engine sits in a kill-on-close job object the server holds: it ends when the server ends, however that happens | `terminal/serve/winjob.py` |
| As a Windows service | Not offered: the request is open, "We have not scheduled it", the command line is the supported path. One user runs the CUDA engine under a service wrapper and reports an access violation in `strata.exe` at each stop, with the next start healthy (0.1.77, open) | [#7077](https://github.com/Niko1221/Strata/issues/7077), [#8999](https://github.com/Niko1221/Strata/issues/8999) |

So S10 is possible, and nothing in it waits for upstream. What stays unproven here is everything a GPU does: no Windows
machine is available, and the CI runner has no card.

**What this keeps**: the engine enum, Strata's keys, checks and render, the pool verbs, the wire. **What it adds**: the
found install, the service `strata_<id>`, a launch and a stop of their own, three machine folders. **What it replaces**:
`%ProgramData%\strata\config\` of sections (1) and (4), where nothing was ever written (decision 2).

**Decisions**

1. **Who installs Strata: an administrator's machine-wide tree, found by a record; our MSI is a later slice.**

   | Option | Cost | Risk | Verdict |
   | --- | --- | --- | --- |
   | (a) The user's own upstream install, found by a record | Least code | It sits in one user's profile: a virtual account cannot read it, and widening its rights would let any program of that user replace what a service runs. `strata update` removes the version folder a running instance uses | Rejected |
   | (b) A tree in our layout, named by `HKLM\Software\strata` `InstallDir`, as llama.cpp's MSI registers itself | One registry read | A tree laid by hand is as safe as its folder's rights; only an administrator can write the record | **Taken, for S10** |
   | (c) Our MSI, per backend, made from upstream's published archives checked against pinned SHA-256 values: no compile, so the GPU-less runner can build it | An installer source, pins at each Strata release, one card family per HIP package, licence texts | Large downloads; the payload is never run on a card here | **Next, S10f**, writing the same record: no code changes when it lands |
   | (d) Our MSI, compiled from source as on Linux | A Windows ROCm or CUDA build | Nothing here can compile it or run it | Rejected |

   The tree is Linux's: `<InstallDir>\<hip or cuda>\{engine,shapes,terminal\current}` and `<InstallDir>\share\versions\{strata,strata-<backend>}`.
   `terminal\current` is a plain folder holding the Terminal zip. `engine\` holds one HIP card family, the installer's choice.
   A backend is installed when `<b>\terminal\current\python\python.exe` is a file (Linux: `<b>/bin/strata`). With no record,
   `strata` stays `unknown-engine` as today: every slice below is inert on a node without Strata.
2. **Folders: `%ProgramData%\private-ai\strata\{config,logs,state}`**, made by the manager. Its parent has the framework MSI's protected DACL, so
   no user can create the folder first; a new folder directly under `%ProgramData%` has no such protection without an MSI.
   `config\`: SYSTEM and Administrators full, services (`S-1-5-80-0`) read, users nothing. `logs\`: services modify, users read, as
   llama.cpp's. `state\`: SYSTEM and Administrators full, services read. **`state\<id>\` is the instance's own**: SYSTEM, Administrators, and modify for
   `NT SERVICE\strata_<id>` alone. Reason: the render `run@<id>.json` lives there and names the program the server starts, so in a folder
   every service may write (llama.cpp's `state\`) another instance's account could change it between the write and the read. The manager makes it when it creates the
   service, before the first start. The DACL is given at creation. The paths go through functions that take the engine
   (`paths::instance_state_of(engine, id)`, `instance_log_of(engine, id)`), Linux's values unchanged.
3. **The service.** `strata_<id>`, `pai-manager.exe run-instance strata <id>`, account `NT SERVICE\strata_<id>`, demand start until boot is enabled, as
   llama.cpp's. `service_name`, `instance_of_service`, `service_spec` and `service_plan` take the engine. **The sync at the manager's start plans each engine
   from its own record**: a record that is unreadable or names no instance plans nothing for that engine, so it deletes nothing; a missing Strata record is not an error.
4. **The launch** is a second launch form, not a translation of the Linux one: `<b>\terminal\current\python\python.exe -m serve.server --engine strata
   --config <run@id.json> --host <h> --port <p> --offline --shutdown-timeout <s> --owner-fd 0`, current directory `terminal\current`, no console window, standard input a pipe the service holds.

   | Way to stop | Verdict |
   | --- | --- |
   | Close the pipe of `--owner-fd 0` | **Taken**: the way Strata's own Windows host does it; a crash of `pai-manager` closes the pipe too, so the server still stops cleanly. Cost: `--owner-fd` is hidden from the help, so a release may change it; S10a checks it against the pinned release |
   | `strata.cmd serve` and Ctrl+Break | Rejected: a service must first give itself a console, and `cmd.exe` stays between the two and handles the break itself |
   | End the process | Only after the deadline: requests are cut and the engine's memory is not released in order |

   The server refuses `--owner-fd` without the environment variable `STRATA_OWNER_ATTEST_KEY` (64 hex digits, random at each launch; found by `installer/ci/strata_contract.py`): the launch adds it when it starts the server (S10d), never a rendered file.

   Environment: what `strata.cmd` sets for its private Python (`PYTHONUTF8=1`, `PYTHONNOUSERSITE=1`, no `PYTHONHOME` or `PYTHONPATH`), `STRATA_NO_ACQUIRE=1`
   (a start never downloads), and `LOCALAPPDATA` and `APPDATA` set to `state\<id>\home`, the counterpart of the Linux unit's `XDG_STATE_HOME`. `STRATA_R9700_Q4_EXACT` as on Linux;
   `ROCM_KPACK_PATH` is not set (upstream's package finds its own `rocm\.kpack`; unverified without a card).
   The launch is built inside the service's main, after it has registered: a bind's 30 s wait ahead of the dispatcher would pass the SCM's start limit.
5. **The render** is `render_run`'s, with three differences on Windows: program names end in `.exe`; `cwd` is resolved without the `\\?\` prefix; `lib_dirs`
   for hip is the engine folder's `BUILD.json` `lib_dirs` joined to it (an absolute entry or one with `..` is refused, a missing file gives `[]`), since the ROCm DLLs are not beside `strata.exe`. The differences are inputs of the function, so
   Linux's tests cover them.
6. **Stop.** The service reports stop pending with a checkpoint every `STOP_TICK`, closes the pipe, and waits `ShutdownTimeout` + 60 s, at most 345 s, 15 under the restart's wait (the server's own steps
   after the drain take up to 50 s: `docs/CLOSING.md`; the 10 s are a preference). Past it, it ends the server, and the job object ends the engine. No snapshot is saved. A Strata service's preshutdown time and the restart's
   wait become 360 s (the 300 s maximum of `ShutdownTimeout` + 60); llama.cpp's stay.
7. **Logs.** The server's output goes to `logs\strata@<id>.log`, the previous run's to `strata@<id>.previous.log`, through llama.cpp's `open_instance_log`; the bff's log route picks the file by engine. The engine's
   own `strata.log` stays in `state\<id>\`, as on Linux.
8. **Stays `not-on-this-os`**: the scan and the prepare (Strata's own tools run as a separate low-privilege job, and Windows has no such job, not even llama.cpp's
   download), `pai strata import` (`strata.conf` is a Linux file). The scan answers `unknown-engine` off Linux today: on Windows it must say `not-on-this-os`, since Strata may be there. The administrator prepares a model with upstream's tools and
   copies it under the node's models folder; the profile names its files. The gateway has no Windows package (GW8).

**Trust boundaries**

| Boundary | Who is checked | What an attacker on the near side can do | Fails closed |
| --- | --- | --- | --- |
| A user to the manager's pipe | the caller's token, `configure` for members of `pai`, as today | a `pai` member writes Strata profiles within the closed lists; no key names a program | an unknown key, no record, no backend: refused before a write |
| The registry record to the manager | only an administrator writes `HKLM` | an administrator can point it anywhere, as llama.cpp's | no record or no tree: `unknown-engine` or `strata-backend-not-installed` |
| One instance's account to another's | the DACL of `state\<id>\` | write its own state and the shared `logs\` and models folder, as a llama.cpp instance can | the render of another instance cannot be read or changed |
| The network to the instance's port | none (no key), Strata's `Host` check | use the model; `--offline` refuses image URLs and tool programs | as Linux |

**Slices**, in order, each test first. "Linux" tests run here; Windows-only code is type-checked here for `x86_64-pc-windows-gnu`.

| Slice | Files | Tests on Linux | What the Windows CI shows | Size |
| --- | --- | --- | --- | --- |
| **S10a the contract with the real Terminal** | `installers-windows.yml`, `xtask/src/ci_windows.rs` | the workflow text: pinned URL and SHA-256, the step's order | the Terminal zip of v0.2.38, checked, runs `python.exe -m serve.server --engine mock ... --owner-fd 0`; `/health` says `loaded: true`; closing its standard input ends it with exit code 0. **If this fails, stop and revise decision 4** | S |
| **S10b install, paths, render** | `core`: `paths.rs`, `bff_cfg.rs`, `strata_cfg.rs`; `manager.rs` `strata_installed_backends` | the Windows render from a fake tree (`.exe`, `lib_dirs`, no `\\?\`), the refused `lib_dirs`, the launch arguments and environment, the backend's marker, the folders per engine; every Linux golden unchanged | those tests on NTFS | M |
| **S10c the service** | `manager/windows.rs`, `windows/scm.rs`, `windows/entry.rs` `run_manager`, a small `windows/` file for the folders' DACLs | names, spec and plan per engine: a `strata_` service is never in llama.cpp's plan, an empty or unreadable record of one engine deletes nothing of either; the three DACL texts | the DACL of `state\<id>\` read back from a real service's account | M |
| **S10d launch, stop, logs** | `windows/entry.rs` (a Strata main beside `instance_main`), `manager.rs` `strata_run`, `strata_scan.rs`, `bff/src/logs.rs` | the stop as a pure loop: pipe closed first, checkpoints, killed only past the deadline; the log's file per engine; the scan's key | type and link only | M |
| **S10e a Strata instance in CI** | `installers-windows.yml`, `ci_windows.rs`, a fake `serve\server.py` for CI | the workflow text | the record, a tree of the real Python and the fake server, and the config files laid by the step; then `pai` starts, reads and stops the instance: the service runs as `NT SERVICE\strata_<id>`, `/health` answers, the log shows the arguments and the clean stop, a second service account cannot read `state\<id>\`, llama.cpp's services are untouched, a manager restart keeps both | M |
| **S10f the MSI** (the user's choice, below) | `installer/strata.wxs`, `installer/dist-sources.psd1`, `xtask/src/windows/`, `licenses.rs`, the workflow | pins, staging plan, the MSI's text as the other two are pinned | silent install, repair, upgrade and uninstall with a small stand-in payload; services stopped and removed | L |

S10 is done with S10a to S10e green in one Windows CI run. **Not shown by any of it**: an engine start, a model, a GPU seen from a service account, speed, the HIP DLL path,
Smart App Control (which can refuse Strata's unsigned programs: `docs/TROUBLESHOOTING.md`), a real `ShutdownTimeout` drain. The docs say "never run on a real machine" for Strata too, and
describe the hand-laid tree as a test layout, not an install guide, until S10f.

**For the user**: (1) S10f now, or when a Windows machine with a supported card exists. Recommended: then. Its payload would be the
first thing nobody could check, and S10a to S10e need nothing from it. Until then no supported way to install Strata on Windows exists. (2) Only with S10f: which HIP card families to package.

### S11: what still points into strata-framework (read 2026-12-23)

- **Content to carry first**: `PLAN.md` 13c "Carried from strata-framework" names open items by that repo's file and line (the owner's choices, its steps 1b to 7, findings lines); each needs its text here, or a word that it is dropped.
- **Live pointer**: the coordinator playbook's line 174 sends Strata trouble to the agent working in that repo. It needs a new addressee, the user's choice.
- **Sources cited**: briefs 98c, 98d and 109 cite its `docs/findings.md`; point them to `docs/strata.md` or leave them as history.
- **History only, nothing to move**: "ported from" comments in `xtask/src/common/strata*.rs`, `xtask/src/linux/build_strata.rs` and `docs/build-compiling.md`, `/opt/strata-hip` as a fixture path in the import's tests and one help example (`crates/cli/src/cli.rs`), this file's records. No build, test or package reads that repo or its folders.
- **On this node** (the user's go-ahead): the package `strata-framework-hip` is already gone; left are the disabled hand-written `/etc/systemd/system/strata.service` and `/opt/strata-hip/` (old `strata.conf` files, which can hold the API key, and two old Terminals).
- **In that repo**: one untracked file (`ink250_B.time`), then the README that points here; archiving waits for the user.

### Trust boundaries and what fails closed

| Boundary | Who authenticates whom | What the attacker on the outer side can do | Fails closed |
| --- | --- | --- | --- |
| `pai`, the bff to the manager | as today (polkit, the pipe's SDDL, `As` for the bff) | a `pai` member writes Strata profiles within the closed lists | an unknown key, a program-running key, a write path outside the two folders, a second model switched on: refused before the write |
| The manager to systemd | root over the system bus | none new | an unknown engine name is never formatted into a unit name (the enum builds it) |
| The instance's port (LAN client to Strata) | none (no key), Strata's `Host` check | use the model, as on any llama.cpp instance's port, on the address the administrator bound | `--offline`: no URL fetch, no subprocess from a request |
| The gateway to the instance | none upstream (first milestone) | as above | unchanged |
| The render to the engine | written by `private-ai` itself at start from root-owned `/etc/strata` files, 0600 in its 0700 runtime folder | `private-ai` could change its own render, but it already runs the engine; it cannot change the inputs | `exe` and `cwd` from the package at each start, never from a profile; a refused render starts nothing |

### Decided by the user (2026-12-16)

1. Install path `/opt/strata/<backend>/`, beside the live `/opt/strata-<backend>/` (the recommendation).
2. No API key on the instance; the gateway holds the keys (the recommendation). The `LoadCredential=` design above stays
   as the record of the rejected option.
3. Strata's own model profile pool in `/etc/strata/models.ini` now, merged by step 32 later (the recommendation).
4. The strata-framework repo is archived whole and its findings move into this repo (not the recommendation, which kept the
   repo for its findings): section (6), slices S0 and S11.

systemd-oomd is decided (2026-12-17, section (3): `ManagedOOMPreference=avoid` on both engines' instance units, slice
OOM1). The switch of :8580 (S9) was made on the user's go-ahead of 2026-12-17.

### Slices (each test first, each leaves a working install; S0 to S8 run nothing on the GPUs)

State (2026-12-18): S0 to S9 built and the switch made (the commits in this part's heading and its sections' headings);
S8d7 not run; S10 and S11 moved to `PLAN.md` step 38. The shape engines' follow-ups SH1 and SH2a are built (section (2),
"The shape engines"); SH2b and SH2c are open in `PLAN.md` 13c.

0. **S0 the findings move in** (independent of every other slice). First the `engine` page type in `tools/site/` (its
   required sections, the front matter `engine: strata`; tester then coder, `cargo run -p docs-site -- --check`), then the
   `docs` agent merges strata-framework's findings by the table of section (6) through the `write-docs` skill, and the
   coordinator moves the plans and open items into `PLAN.md`. Done when: `--check` passes, every strata-framework finding
   that holds a value is in a page or named in the report as dropped (with why), no page carries a local path, a host name
   or a key, and `docs/README.md` lists `strata.md`.
1. **S1 xtask products.** `xtask build|package|install [llama.cpp|strata|pai]`, `llama` and `framework` as aliases, `strata`
   refused without `--backend` (naming both). Done when: the parse tests pass and `xtask build pai --dry-run` (or the
   phase's existing check) builds what `framework` built.
2. **S2 xtask configure and build of Strata (Linux).** The `[strata]` part of `config-build.toml`; the release tag; the pinned
   llama.cpp clone; the engine, shapes, RCCL and Terminal steps, each a tested command line (the bats tests of
   strata-framework, ported). Done when: a real `xtask build strata --backend hip` (CPU compile only, the coordinator) leaves
   a stage equal in its file list to the one strata-framework's `02-build.sh` leaves for the same tag.
3. **S3 xtask package of Strata.** The three packages, the unit and target text (with `ManagedOOMPreference=avoid`), the
   tmpfiles line, the version files, the licence table extended to Strata's libraries. Done when: `dpkg-deb -c` of each shows
   the layout above, no path in common with `strata-framework-hip` (`dpkg -L`), and every ELF library under `engine/` has a text.
4. **S4 the engine enum (pai-core, manager).** `Engine`, the per-engine folder, the version files, the unit name per engine,
   the node-wide id draws and port rule; Strata not yet creatable. Done when: today's tests pass unchanged and new ones show a
   port held by an instance of one engine refused for the other, an id drawn skipping both folders, `unknown-engine` for
   `strata` while its version file is absent.
5. **S5 Strata's keys, checks and render (pai-core).** `StrataServer`, the two closed lists against the packaged release's
   flags, the path rules, `strata-one-model`, `strata-one-address`, the render with a golden test in fixed key order. Done
   when: a fixture shaped like the live run config renders to it (paths and key aside) and each refusal has its test.
6. **S6 the Strata instance**, in three slices (S6 decisions, section 3), each green on its own:
   - **S6a the pure parts.** `paths::strata_install_dir`, `paths::strata_run_config`, `strata_cfg::serve_args`,
     `health_is_ready`, `strata_health_of`, the `run-instance strata <id>` parse (`RunStrata`), `launch_target` for
     Strata's argv and the per-engine health in `wait_ready`, `check_one_address` taking `localhost` alone. Done when:
     unit tests pin the argv (order, no `--quiet`, 30 when unset), ready only for `loaded: true`, a 200 with `loaded:
     false` is `Loading`, a python `strata.py serve` argv gives its host and port, `run-instance strata <id>` parses.
   - **S6b the launch.** The assembly of the render's inputs from the files, the write of the runtime `run@<id>.json`, the
     log move, the `Command`, and the `RunStrata` dispatch. Done when: under the isolated data root a fixture instance
     renders into `<data root>/strata-run/<id>/`, the previous log is moved, a record outside Strata's folder is
     `NoConfig`, and the e2e spawns the `Command` (no exec) of a fake `bin/strata` that answers `/health` with
     `loaded: true`, read `Ready` by `strata_health_of`.
   - **S6c the manager's verbs.** `ServiceControl` with `(engine, id)`, `instance_engine`, `CreateServerProfile`,
     `CreateInstanceProfile` and `CreateInstance` in Strata's folder, start judging the render, stop, remove; PROTOCOL.
     Done when: the fake service records `strata@<id>.service` for each verb on a Strata instance and
     `llama.cpp@<id>.service` unchanged for llama.cpp's, a create writes `[<id>]` with `Engine = strata` only in Strata's
     record, a start with two Shadows on is refused `strata-one-model` before the service is asked, today's tests pass.
   - Writing Strata's model pool and Shadows through the manager with S5's checks is not in S6: designed in section
     (8), slices S7m1 to S7m6. The real check on the node is decision 8, after the S3 install go-ahead.
7. **S7 the gateway, the observer, `pai`, the bff.** `GatewayConfig` with Strata instances, the observer's unit map,
   `GET /api/engines`, `pai` naming the engine. The manager's reads and writes of Strata's pools, S7m1 to S7m6
   (section (8)), before the bff routes of briefs 98 to 98d. Then the web UI from a designer's brief (S7w).
8. **S8 import of a `strata.conf`.** `pai strata import <conf>` (configure): the conf and its `PROFILE` run config become a
   server profile, a model profile and a Shadow; read only on the source; a key outside the lists refused by name. Done when:
   the live conf's shape imports in a test with its key left out. The import must point an `expert-profile-save` at the
   instance's state folder (section (7), decision 11). Designed 2026-12-17 in section (9): slices S8a to S8c.
   - **S8d Strata's model files** (user, 2026-12-16: before S9): scan, prepare and download through Strata's own
     installer as a second kind of the manager's download job, slices S8d1 to S8d8 in section (7).
9. **S9 the switch on this node** (the user's go-ahead, GPUs): above. Then `llama.cpp@.service` takes the oomd line with the
   next llama.cpp install.
10. **S10 Windows**: designed 2026-12-23, slices S10a to S10f in section (12).
11. **S11 archive strata-framework** (after S9, the user's word): its README points to this repo, the repo set read-only
    (archived on its host); the live `strata-framework-hip` package removed with the hand-written `strata.service` (both
    actions with real effects, the user's go-ahead). Done when: no unit or package on the node comes from it. What still
    points there: "S11" after section (12).

### Questions only the user can answer (still open)

1. systemd-oomd: decided by the architect 2026-12-17 (section (3), slice OOM1): `avoid` on both engines' instance units
   only. The user may still choose `omit` or the framework's services too.
2. The switch of :8580 (S9): done 2026-12-17 through the import (S8, section (9)), on the user's go-ahead.
3. (S8d's four questions were answered on 2026-12-16: section (7), "Decided (S8d, 2026-12-16)".)
4. Section (8), decided overnight 2026-12-16, for review: (a) a Strata configuration added while another is on arrives
   switched off, one added with none on arrives on, the prepare job included (recommended; the alternative refuses the
   add with `strata-one-model`); (b) profile names unique per kind per engine, not across engines (recommended: the
   rule S6c built for server profiles; the alternative judges both folders at every name write); (c) deleting a
   Strata model profile never deletes files, its prepared files staying in `<ModelsDir>/strata/` until a later cleanup
   design (recommended); (d) a save of Strata's pool cannot add or remove a profile (`strata-pool-sections`;
   recommended: create and delete own those rules).

## Engine-neutral model profiles (step 32, closed 2026-12-23; user 2026-12-15): designed 2026-12-18 (option B, the user's choice the same day); built, the migration on

The requirement (user, 2026-12-15): the model's own settings in a model profile are written with neutral names, and each
engine's render translates them; the Shadow is the model's form for one engine, in that engine's terms. Done when today's
profiles migrate with an unchanged llama-server render. The user's answers (2026-12-18): ONE model profile for both
engines; the spellings `temperature` and `repetition-penalty`; a save naming `temp` or `repeat-penalty` is refused, naming
the new key; neutral names on macOS too.

### Background: what the two pools hold (read 2026-12-18)

- **llama.cpp** (`/etc/llama.cpp/models.ini`): an open key set, llama-server's preset keys; the manager names two lists,
  `checks::PLACEMENT_KEYS` (the Shadow's) and `MODEL_PROFILE_STAY_KEYS` (the profile's). The render
  (`assign::render_profile`) copies each original's lines verbatim, then writes the Shadow's keys over them. llama.cpp's
  preset reader maps every spelling of an option to it (`common/preset.cpp` `get_map_key_opt`, release v1.2.0):
  `temperature` already reads as `--temp` (`common/arg.cpp:2007`); `--repeat-penalty` has no other spelling
  (`arg.cpp:2082`); `--reasoning-effort` takes `minimal` to `max`, `xhigh` included (`arg.cpp:3801`).
- **Strata** (`/etc/strata/models.ini`): the closed `strata_cfg::MODEL_KEYS`, mapped to the run config by its render
  (section (2) of "Strata as the second engine", S5 decision 3); its sampling keys already have the neutral spelling.
- **The one model on both engines on this node** (Swift-Qwen4-35B-A3B-Q8_K_XL: llama.cpp `7453ad0c`, Strata `5e1a6831`,
  the same `display-name`) shares its name and its sampling values. Everything else differs: every file (Strata's
  `mmproj` is its own copy under its models folder, its `native` a prepared trunk), the speculation (llama.cpp
  `spec-type` n-gram; Strata `spec`, `spec-min-p`, `mtp`), the chat keys (llama.cpp's only), `reasoning-effort` (Strata
  only), and the sampling keys each sets (Strata also sets `min-p 0.0`, `presence-penalty 0.0`, `repetition-penalty
  1.0`, which llama.cpp's section leaves at llama-server's defaults).

### The neutral vocabulary

| Neutral key | llama.cpp key (render) | Strata key (run config) |
| --- | --- | --- |
| `display-name` | never rendered (the section header) | `model_name` |
| `temperature` | `temp` | `sampling.temperature` |
| `top-k` | `top-k` | `sampling.top_k` |
| `top-p` | `top-p` | `sampling.top_p` |
| `min-p` | `min-p` | `sampling.min_p` |
| `presence-penalty` | `presence-penalty` | `sampling.presence_penalty` |
| `repetition-penalty` | `repeat-penalty` | `sampling.repetition_penalty` |
| `reasoning-effort` | `reasoning-effort` | `reasoning_effort` |

- A key joins the table only when both engines read it with one meaning. **Not neutral:** the chat template keys
  (llama.cpp's alone), speculation (two mechanisms: a draft model or n-grams against MTP heads), the model files (each
  engine's own), context and every hardware key (the Shadow's, in the engine's terms: the 2026-12-15 ruling).
- **Values.** A neutral value is judged by every engine the profile has a form on (Strata's `top-k` is 1 to 64,
  llama.cpp's has no bound), each refusal with its engine's key.

### Options (kept for the record)

| Option | Verdict |
| --- | --- |
| A. Each engine keeps its pool, the shared keys spelled alike in both | Not taken (user, 2026-12-18): a model on two engines stays two profiles |
| **B. One neutral record per model, plus a form per engine: a section of the same id in that engine's pool** | **Taken** (user, 2026-12-18) |
| C. One pool holding both engines' keys, one engine's prefixed | Rejected: every reader changes, a Strata typo becomes a llama.cpp key llama-server refuses at start |

### Design (B)

1. **Files.** The record: **`model-profiles.ini`** in the framework's config folder (`paths::system_config_dir`: Linux
   `/etc/private-ai/`, Windows `%ProgramData%\private-ai\config\`), one section `[<id>]` per model profile holding
   `display-name` and the neutral keys, nothing else; root 0644 as the pools; written by the manager only (a client
   reads it through `ReadFile`, writes it only through the verbs below). It is the framework's, not an engine's: it
   outlives an engine's removal, and llama.cpp's MSI checkbox that deletes `%ProgramData%\llama.cpp\` takes only the
   llama.cpp forms. The forms stay where they are: `[<id>]` in llama.cpp's and Strata's `models.ini`, each holding that
   engine's keys only (files, chat, speculation, engine-only sampling such as llama.cpp's `backend-sampling`); `[*]`
   stays llama.cpp's form-level defaults, never split into the record (point 6). The tags move to the node: **`model-tags.ini`** in the same
   folder, the two engine files merged (ids are node-wide, so they never collide) and then removed.
2. **The model profile is the join by id.** Profile `m` = the record `[m]` (empty when missing) plus each engine's form
   `[m]` (absent when missing). It exists when any part exists; it is on engine E when E's pool holds `[m]`. Every
   intermediate state of a write is then a valid state: a record with no form is a profile on no engine (the web UI
   offers to add one, or to delete it); a form with no record (a hand edit) is a profile with no neutral keys, served
   under its id as a nameless profile is today.
3. **One read for every pool reader: `pai_core::model_pool::view(engine, record, form) -> String`.** It gives the text
   of today's engine pool: each form section with the record's neutral keys appended in the record's order, translated
   to the engine's names (`temperature` to `temp`, `repetition-penalty` to `repeat-penalty` for llama.cpp; Strata's are
   its own), `display-name` included. The readers switch from the raw file to the view, one call each, and keep their
   logic: the llama.cpp render (`assign.rs`), the Strata render, `served_name`, the gateway map (`gateway.rs`), the scan
   (`strata_scan.rs:236`), the delete-with-files keep rule (`remove_files.rs` 141 to 340), the download's dedupe
   (`download.rs:772`), the re-key (`rekey.rs`), the launch (`manager.rs` 651, 807; `launch.rs` 645, 674), bench's entry
   lookup (`bench/record.rs`, `bench/sweep.rs`), `pai`'s reads (`cli.rs`, `model_profiles.rs`, `server_control.rs`,
   `runstate.rs`), the bff's (`model_profiles.rs`), and `service.rs`'s (names, tags prune, Shadow adds, model info, the
   render pass, the checks: the sites at 2402, 3512, 3959, 4077, 4730, 5096, 7226, 7261, 8187, 10634 to 10684, 11555).
   With no record file the view is the form, so the readers can switch before the migration exists.
4. **Names and ids.** Names are unique node-wide among the records (`profile-name-taken`, judged against the one file
   instead of per engine: section (8) decision (b) changes for model profiles; server and instance profile names stay
   per engine). Ids were already drawn node-wide (`draw_model_profile_id_also`), so the two pools hold no common id.
5. **Writes, under `writing`, each file replaced atomically, in an order whose every crash point is a state of point 2.**
   Create: record, then form. Delete: forms (llama.cpp's, then Strata's), then the record, then the tags prune. Save:
   record, then form; a crash between leaves the new neutral keys with the old form, a valid profile, and the client's
   revision no longer matches, so it re-reads. Tags: the node's file. No journal is needed: there is no state to roll
   back, only one to finish by saving again.
6. **Checks.** A form holding a neutral key, `model-profile-neutral-in-form` (key); the record holding any other key,
   `model-profile-engine-key` (key); a llama.cpp form naming `temp` or `repeat-penalty`, `model-profile-neutral-name`
   (key, neutral key: the user's answer 3); a neutral value refused by an engine the profile has a form on, that engine's
   refusal. Each is a keyed `checks::Refusal`, one new key each in `cli.toml`. The old-spelling rule is judged first and
   wherever `temp` or `repeat-penalty` appears (a form, `[*]`, the record), so a record holding `temp` is
   `model-profile-neutral-name`, not `model-profile-engine-key`; `display-name` in a form is
   `model-profile-neutral-in-form` (the name is the record's). llama.cpp's `[*]` is the one form section that may hold
   neutral keys, spelled the neutral way: it is llama.cpp's default for every profile, overridden by a profile's record;
   the migration renames its `temp` and `repeat-penalty` as in any section, and the render translates them back.
7. **Verbs and PROTOCOL 27.** `WriteFile` and `WriteFileIf` of an engine's `models.ini` stay (`pai`'s whole-file edit),
   judged with point 6, plus the record file by its name. New, each with its `As` form: `UpdateModelProfile(profile, engine,
   values, form, revision)` (not `SetModelProfile`, a retired verb), the page's save of the record and one form in one
   `writing` hold, `revision` the profile's view text for that engine; `RemoveModelProfileForm(profile, engine)`, which refuses while an instance profile of that
   engine holds a Shadow of it (`model-profile-assigned`, as the delete). Changed: `CreateModelProfile*` and the copy write
   a record and forms; `SetModelProfileName` and `SetModelProfileTags` write the node's files; `ModelInfo` takes an engine
   (the facts of that form's file); `StartStrataPrepare` loses its `name` (point 9). `ProfileNames` reads the record.
   The packages install bff, manager and `pai` at one version, so the bump needs no fallback.
8. **The render.** llama-server gets the same flags: the view of a migrated pool holds, per section, the same keys and
   values as before (the two translated back), so llama-server parses the same preset and the args per model are the
   same. **What may change in `models@<id>.ini` bytes**: only the line order inside a section (the neutral lines come
   after the form's) and the neutral lines' own spacing (`key = value`, as the record writes it); never a header, a
   section's order, a key, a value or a comment's text (a comment stays with the form). Strata's `run@<id>.json` keeps
   its bytes (its render writes a fixed key order). **Nothing restarts**: the manager starts and restarts nothing on a
   render change, and the router unloads a model only when its options change, which they do not. But the `applied`
   digest of a running instance covers the render's bytes, so its page would show "restart pending". The migration
   re-stamps it (point 10) only where the old render and the new one parse to the same sections, keys and values, and
   the old digest was the old render's: then nothing shows pending, and a real change still does.
9. **The prepare** (section (7) of "Strata as the second engine"): from a model profile with a llama.cpp form, it adds the
   Strata form `[m]` to the SAME profile (the record shared, no new profile, no name to choose); a profile that already
   has a Strata form is refused `strata-form-exists` (remove it first); a neutral value Strata refuses (`top-k = 0`) is
   refused before the job starts, with Strata's key. The Shadow it adds names `m`.
10. **The migration** (a start-time step after step 4, the Shadows, before step 5; DATA-MODEL.md section 4). Runs when the
    record file is missing and a pool holds a section, or when a form still holds a neutral key.
    1. Backups, once: `models.ini.pre-neutral` in each engine folder, `model-tags.ini.pre-neutral` beside each tags file.
    2. Split: each section of llama.cpp's pool, then Strata's, gives its record (`display-name` and the neutral keys,
       `temp` and `repeat-penalty` renamed) and keeps the rest as its form. An id in both pools stops the step, logged,
       nothing written.
    3. Names: the migration never merges. A record whose name (any case) an earlier record took keeps its id and takes
       the free-name rule's `<name>_cp01` (then `_cp02`...): llama.cpp's pool is read first, so across engines Strata's
       record is the renamed one, and within one pool (a hand edit) the later section. The served names do not move:
       every Shadow carries its `display-name` since step 4, and a Shadow without one (a hand edit) is given the served
       name it had before the rename. Each rename goes to the action log.
    4. Writes: the record file, the node's tags file, then each form stripped of its neutral keys, then the engine tags
       files removed, then the `applied` re-stamp (point 8). A start after a crash resumes: a form's neutral line is
       dropped when the record holds that key with the same value, moved when the record lacks it, and kept and logged
       when the two differ (its saves refused by point 6 until one goes).
    5. Idempotent: a migrated tree answers the same bytes.
11. **Two profiles of one model become one by hand, once, not by code** (user, 2026-12-18: "merge the profile outside the
    code, do not create procedure"). On this node the Swift pair (llama.cpp `7453ad0c`, Strata `5e1a6831`, renamed
    `<name>_cp01` by the migration) was merged by hand on 2026-12-22, keeping Strata's sampling. A correct hand merge of two migrated profiles, `keep` (here the llama.cpp id) and `other`, each with a
    form on a different engine:
    - **Before:** stop the manager (`systemctl stop private-ai-manager`, the instances keep running) and copy every file
      below aside.
    - **`/etc/private-ai/model-profiles.ini`:** `[keep]` takes the neutral values wanted (here `5e1a6831`'s: `temperature`,
      `top-k`, `top-p`, `min-p`, `presence-penalty`, `repetition-penalty`, `reasoning-effort`) and keeps its
      `display-name`; `[other]` removed.
    - **The other engine's `models.ini`** (here `/etc/strata/models.ini`): the header `[other]` becomes `[keep]`, its
      lines unchanged (they are form keys only after the migration).
    - **That engine's `instance-profiles.ini`**: every `same-as = other` becomes `same-as = keep`; the Shadows' own ids
      and `display-name` unchanged, so no served name moves.
    - **`/etc/private-ai/model-tags.ini`:** `[other]`'s tags joined into `[keep]`, `[other]` removed.
    - **Nothing else names a model profile id** that this pair uses: `instances.ini`, the server profiles and the
      renders do not (the renders are rewritten at the start).
    - **After:** start the manager; its start's render pass (DATA-MODEL.md section 4, step 6) rewrites each
      `models@<id>.ini`, and `run-instance` writes `run@<id>.json` at the Strata instance's next start; a download or
      prepare job row that named `other` keeps that id as its `source`, a display only; the llama.cpp instances serving `keep` show "restart pending" (their values changed), restarted on the
      user's word. Rollback: stop the manager, put the copies back, start it.
12. **`pai`, and macOS** (the user's answer 4; revised 2026-12-22 on what the code does). `pai` has one seam for the pools,
    `server_control::Backend` `read_config` and `write_config`, and it hides the split there, so every reader and writer
    behind it keeps its logic: **a read of `models.ini` answers the view, a write of it splits the text again** and
    writes the record (only when a value moved), then the form. Sections of the record that the written text does not
    hold (another engine's) stay byte for byte. No verb is added and `pai` does not need `UpdateModelProfile`: it has no
    command that sets a sampling key.
    - **Under the manager** the two files go through `ReadFile` and `WriteFile`. No record (the migration stopped): the
      text is read and written as it is, and `pai` never makes the first record (the manager refuses it too).
    - **On macOS** the record is `paths::config_dir()/model-profiles.ini`, made by `pai`. The parked
      `models.ini.disabled` is a second form over the same record. At its start `pai` runs the manager's own migration
      plan on the per-user files (`neutral::plan`, moved to `pai-core`: one rule for a conflict on every OS), with the
      `.pre-neutral` backups. Before it starts llama-server it writes the view, without `display-name` (llama.cpp
      refuses a key it does not know), to `<data root>/state/models.ini` and passes that file to `--models-preset`; a
      failed write refuses the start. As built (NB9d, 2026-12-22): both files are llama.cpp forms; an id in both is an
      interrupted switch, never a refusal; a delete and a rename take the record's section with them, and a rename
      removes a stale twin in the other file; the start's notes come from `cli.toml`, and a value written by hand that
      the record contradicts is named at every start and dropped at the next save. Tested on Linux through `Backend::Direct`,
      built in CI; no Mac has run a model.
    - **The names a user meets.** `model-profile show` prints `temperature` and `repetition-penalty`. A benchmark's own
      `--temp`, a spec's `temp` and the parameters recorded in `bench.db` keep their spelling (point 15).
13. **The web UI** (for the designer): one Model profiles list, not one per engine, each row with its name, an engine
    badge per form, the tags; the page in two parts: the model (name, sampling, tags: the record) and one part per
    engine form (llama.cpp: files, chat, speculation; Strata: shape, files, speculation), with "Add to Strata" (the
    prepare) and "Remove from <engine>" (`RemoveModelProfileForm`); no merge action (point 11); the
    instance profile pages are unchanged (Shadows). The bff serves one document `{id, name, values, tags, forms:
    {"llama.cpp": {...} | null, "strata": {...} | null}, revision}`.
14. **Security.** No new boundary or identity: the record file sits beside `bff.ini` and `manager.ini`, written by the
    manager as root, read by the same accounts as the pools today; the rights are those before the split (`tune` for the
    keys of the record and the forms, `configure` for the names and the tags; NB9a.5). The split moves lines between
    files as they are, renaming two exact keys; values are never
    parsed into anything but the same text.
15. **Kept**: the two engine pools as the forms, the Shadows, ids, the renders' logic, server and instance profile names
    per engine, bench specs and `bench.db` (their `temp` is the benchmark's own vocabulary). **Moved**: names, neutral
    keys and tags to the framework's folder. **Removed**: the engine tags files, llama.cpp's spelling of two keys.

### Slices, in order

1. **NB1 pai-core: the vocabulary, the split and the view.** Done when: unit tests split a fixture pool of each engine and
   join it back with `view` to the same sections, keys and values (`temp` restored), comments kept with the form; the
   per-engine value judgement of a neutral key.
2. **NB2 the render on the view.** A `same_preset(a, b)` helper (sections, keys, values equal). Done when: golden tests
   of the llama.cpp render before and after a split are `same_preset`, differing only in line order; Strata's
   `run@<id>.json` byte-identical.
3. **NB3 the readers switch to the view** (no record file yet, so no behaviour changes). Done when: the existing suites
   stay green, and one test with a record file present shows the name and sampling read from it in the render, the
   names, the gateway map and the model info.
4. **NB4 the migration** (point 10, with the `applied` re-stamp). Done when: an isolated-data-root e2e with two pools
   holding a Swift-shaped pair (one name on both engines) gives two records, Strata's renamed `<name>_cp01`, served
   names unchanged, every instance re-stamped where `same_preset`; two same-name sections in one pool are renamed the
   same way; an id in both pools writes nothing; a second start writes nothing; a start after a crash finishes the split.
5. **NB5 the writers and PROTOCOL 27** (points 4 to 7): create, copy, delete, rename, tags, `UpdateModelProfile`,
   `RemoveModelProfileForm`, the checks of point 6, on the pipe and the bus. Done when: unit and e2e tests per verb, the
   write order pinned by a test that stops between the two files and reads a valid profile.
6. **NB6 the prepare adds a form** (point 9) and `ModelInfo` by engine. Done when: a manager test prepares from a
   llama.cpp-only profile and reads one profile on two engines; `strata-form-exists`; a `top-k = 0` refused before the job.
7. **NB7 bff** (the document of point 13, the new routes, the README). Done when: route tests with a stub client.
8. **NB8 web UI** (designer brief first). Done when: the fe tests, the type check and the UX check pass.
9. **NB9 the switch-on** (cut 2026-12-22 from the code). Each slice is deployed with the gate off, except the last.
   What the code has right already on a migrated tree: the renders and `run-instance` of both engines, the gateway map,
   `ProfileNames`, model info, the scan, the downloads, the create, copy, delete, rename and tags verbs, the bff's
   document and list. `pai-gateway` and the observer read no pool. `tags_file_in` already picks the node's tags file for
   every manager read and write but one, `ReadFile` (NB9a.1).

   **NB9a the manager on a migrated tree** (`manager/service.rs`, `remove_files.rs`, `core/src/model_pool.rs`,
   `manager/neutral.rs`). Done when unit tests on a migrated fixture show:
   1. `ReadFile` of `model-tags.ini` and of `strata/model-tags.ini` answers the node's file (`file_path` and the Strata
      branch of `read_file` name the engine folder, whose file the migration removes: the web UI would show no tag).
   2. A neutral value llama.cpp cannot read (`temperature = abc`, `top-k = 1.5`) is refused, naming the neutral key and
      with nothing written, by `UpdateModelProfile`, the create and a `WriteFile` of the record, when the profile has a
      llama.cpp form; and one Strata cannot read, when it has a Strata form (point 6; today the llama.cpp rules judge
      the form alone, which no longer holds those keys).
   3. `view` and the migration's plan match a section id in any letter case, as every other lookup.
   4. The linked files' `used_by` and the `model-profile-file-shared` refusal show names, not ids.
   5. A `WriteFile` of the record keeps the names the file holds (`keep_held_names`, as a save of `models.ini` did): it
      asks `tune`, and a rename is `configure`'s.

   **NB9b the start around the migration** (`service.rs` `start_up` and `neutral_step`, `rekey.rs`). The gate is still
   off: the tests call `migrate_neutral`, and `start_up`'s condition is a function of its inputs. Done when:
   1. The migration is skipped after a failed step 1 or a failed re-key (`shadows_ok` is true in both cases today). Else
      the record is keyed by names the next start's re-key changes, and names and sampling are lost.
   2. The profile re-key renames the record's section with the form's (`apply_map_models` over the record, first, with
      its `.pre-uuid` backup): a profile imported or added by hand under a name keeps its sampling at the next start.
   3. A successful run on a tree with no record writes one even when empty. Else a pool of nameless profiles has its tags
      moved to a file nobody reads, and a fresh node keeps the old shape until some later start.
   4. The `applied` re-stamp writes through an `O_NOFOLLOW` descriptor, as `read_applied` reads: the instance's account
      owns that folder and the manager is root.

   **NB9c `pai` under the manager** (point 12; `app/src/server_control.rs`, `model_profiles.rs`, `hf.rs`, `migration.rs`,
   `cli/src/cli.rs`; the split-back function in `core/src/model_pool.rs`). `pai model-profile` has `list`, `show`,
   `delete`, `enable`, `disable`, `download` and `fit`; there is no `set`, `new`, `copy` or `rename`. Done when tests over
   the fake client with a record show:
   1. `list`, `show`, `delete` and the bench commands find a profile by its name; a bench record's `preset` parameters
      hold the sampling.
   2. A sweep of a form key writes `models.ini` with no neutral key and leaves the record's bytes, the name included
      (`edit_section` must spare the name key, as it spares `fit`; today only the manager's `keep_held_names` restores it).
   3. `config import` of a pool with `temp` and `repeat-penalty` puts them in the record, a second run adds nothing (it
      finds the held profiles by name), and a refused `models.ini` puts the record's old text back.
   4. The local download path (Windows, where the manager has no download job) creates with the neutral names.
   5. `show` prints the neutral names. With no record every answer and write is today's.

   **NB9d macOS** (point 12; `server_control.rs` `Direct`, `runstate.rs`, `migration.rs`, `core/src/paths.rs`,
   `neutral.rs` moved to `pai-core`). It does not hold the gate, which is the manager's: it may follow NB9e. Done when
   tests over `Backend::Direct` show the start's split with its backups and a second one that writes nothing; a save, a
   switch off and on and a rename keeping the sampling, no file of ours holding `temp`; the launch and `command_line`
   naming the view file, written first; and the macOS CI is green.

   **NB9e the gate on**: `NEUTRAL_MIGRATION_AT_START` and its condition removed, the migration a plain step of `start_up`;
   the `node-ops`, `optimize-preset` and `fit-config` skills and `crates/README.md` say where the names, sampling and
   tags live. Done when `start_up` on the two-pool fixture writes the record and the node's tags file, its renders are
   `same_preset` and nothing is pending; a second start writes nothing; the manager suite is green; and the Windows CI
   (fresh install, repair, uninstall) is green with a check that `model-profiles.ini` exists after the install.

### The first migrating start (NB9e)

- **Order**: the manager migrates before it owns its bus name, and both instance units are ordered after it
  (`Type=dbus`, `After=private-ai-manager.service`), so at boot an instance starts on the migrated tree. If the manager
  fails, the instances start all the same: a llama.cpp one reads only its last render `models@<id>.ini`, whole and
  unchanged; a Strata one joins the record and its form itself, and every point below gives it the same values.
- **Crash points** (each file replaced atomically, in this order: backups, the Shadows' names, the record, the node's
  tags, the forms, the engine tags, `applied`). Before the record: nothing changed but an explicit served name. After the
  record: a form still holds what the record holds, the view gives the same values, the next start finishes. After the
  forms, before `applied`: the next start has nothing left to split and does not re-stamp, so a running instance shows
  "restart pending", falsely, until its next start. Accepted: the window is short and nothing is lost.
- **Running instances** are not touched: llama-server keeps its arguments, and the router sees the same options when it
  re-reads its file. A running Strata instance whose profile was renamed `_cp01` does show "restart pending" (its input
  digest counts the profile's name, and only llama.cpp's `applied` is re-stamped); its run config does not change.
- **The way back.** The package before NB9e knows the record (NB3, NB5, NB9a to c), so going back one package needs no
  file restored. `WriteFile`, the pages and `pai` go on working on the migrated tree. Only a package before NB3 needs
  the old files: stop the manager; move each `.pre-neutral` file over its original in `/etc/llama.cpp`, `/etc/strata` and
  `/etc/private-ai`; remove `model-profiles.ini` and, when it had no backup, the node's `model-tags.ini`; install; start.
  Move, not copy: a backup already there is never rewritten, so a stale one would be kept by the next migration.
  Edits made since the migration are lost.
- **Windows** (type-checked, then CI with the minimal engine and a fresh install only): never run there: the split of a
  pool with content, the re-stamp of a running instance, the replace of a file another process holds open, the local
  download path. A real upgrade is on the test plan's machine.

10. **Deploy check of NB9e** (coordinator; reading only, no value of a Strata file printed).
    - **Before.** No bench, sweep, download or prepare running, no `sweep-pending-*.json`, no hand edit of the pools in
      progress. Copy the installed version's four framework packages out of `dist/` (a package of the same version
      overwrites them). Copy aside, readable by root only, `/etc/llama.cpp`, `/etc/strata` and `/etc/private-ai`. No id
      in both pools. Note each unit's `ActiveEnterTimestamp`, the pending flag of each instance, `ProfileNames`, and the
      tags the web UI shows. No `strata@` instance ran on 2026-12-22, so there may be no `run@<id>.json` to compare.
    - **After.** Both instances still active with the same timestamp. Each `models@<id>.ini` holds the same sections, keys
      and values as its copy, and `launch@<id>.ini` the same bytes; `run@<id>.json`, where one exists, is compared after
      that instance's next start. No new "restart pending". The action log has one line per Strata record renamed
      `<name>_cp01` (two on this node: `5e1a6831` and `2530fe0d`, which share a name with a llama.cpp profile), no "kept in the form" and no `migrate` failure. `model-profiles.ini` holds every profile, no form a
      neutral key, the engine tags files are gone, their `.pre-neutral` copies are there, and the tags still show in the
      web UI. `pai model-profile list` shows names, `show` the sampling. Restart the manager once: no file changes. A
      request to the running model still answers under its served name.
    - **Then** the hand merge of the Swift pair (point 11), after which only its running llama.cpp instances show pending.
      The merge of two values that differ is the first change of a served sampling; its own copies are its way back.

### The user's answers (2026-12-18)

1. The Swift pair is merged by hand, once, with Strata's sampling, not by the migration and not by a verb (point 11;
   the user, 2026-12-18: "merge the profile outside the code, do not create procedure").
2. `applied` is re-stamped where the render parses the same (point 8).
3. The record lives in `/etc/private-ai/model-profiles.ini` (point 1).
4. A prepare onto a profile that already has a Strata form is refused, `strata-form-exists` (point 9).

## One copy of the GPU runtimes for every engine (`PLAN.md` step 43, user 2026-12-22: smaller packages): designed 2026-12-23, GS1 to GS4 built (Linux, ROCm), CUDA and Vulkan as designed

**Decision** (architect, the user away). Two stages. (1) GS1, now: `strata-hip` stores each repeated file once, by hard links;
same paths, same bytes, no change for any program. (2) GS2 to GS4, after GS1: the ROCm runtime becomes one package versioned by
its dist, `private-ai-rocm-<dist>`, which `llama.cpp-rocm` and `strata-hip` link to; GS2 is a check on the GPUs that must pass
before anything of it is built, and if it fails the step stops at GS1. CUDA, Vulkan, Windows and macOS stay as they are: nothing
is installed twice there.

### What is installed (measured on this node 2026-12-23)

`strata-hip` 0.2.38+pai1, `llama.cpp` 1.2.0+pai4+b13550, `-rocm` 10.2.0, `-cuda` 13.5.0+nccl.2.32.6, `-vulkan` 1.4.363.1; size,
sha256 and `readelf -dn` of every file `dpkg -L` lists. Both engines were built against TheRock 10.2.0.

| Package | Installed, bytes | `.deb`, bytes |
| --- | --- | --- |
| `strata-hip` | 6,169,100,458, of which 2,738,307,367 are repeats of a file in the same package | 2,097,901,772 |
| `llama.cpp` | 2,391,207,741 (`libggml-hip.so` alone 2,020,913,968: llama.cpp's own code, no runtime) | 302,952,446 |
| `llama.cpp-rocm` | 1,781,295,188 | 891,585,824 |
| `llama.cpp-cuda` | 808,518,970 | 606,579,634 |
| `llama.cpp-vulkan` | 4,513,962 | 1,078,980 |

The ROCm libraries. "Strata copies" are byte-identical to each other in every row; the sha256 is its first ten digits.

| SONAME | Bytes | Strata copies | sha256 in Strata | sha256 in `llama.cpp-rocm` |
| --- | --- | --- | --- | --- |
| `librocroller.so.1` | 233,582,112 | 3 | 96af13e1ac | 361c70e286 |
| `libamd_comgr.so.3` | 169,287,312 | 5 | 7dc4660462 | b19f2fca34 |
| `librocsolver.so.0` | 34,145,152 | 3 | cae6078814 | 6a0f7acc74 |
| `librocblas.so.5` | 27,751,296 | 3 | 91b67dd709 | af69df3c27 |
| `librccl.so.1` | 7,541,632 | 1 | d6a3b1d3f2 | e298496cd3 |
| `libamdhip64.so.7` | 6,576,952 | 5 | 52b2edc458 | 5f6db6a464 |
| `libtensilelite-host.so.1` | 6,510,768 | 3 | d19826d2ff | fe0f2a2f19 |
| `libamd_smi.so.27` | 5,540,728 | 1 | 49d82fdb61 | 01e1eafa81 |
| `libhsa-runtime64.so.1` | 5,011,616 | 5 | a43e87c1ed | 28bb6fb691 |
| `libhipblaslt.so.1` | 3,376,000 | 3 | 2be333291d | 2a10b4ff87 |
| `libhipblas.so.3` | 948,584 | 3 | ca4743783d | add4ca5f0e |
| `librocprofiler-register.so.0` | 977,160 | 5 | 80e03cc088 | the same |
| `librocm_sysdeps_*`, `liborigami.so.1`, `librocm_kpack.so.0`, `librocm-core.so.1`, `libroctx64.so.4` | under 1.2 MB each | 1 to 5 | | six the same, the others differ |

- **The differing hashes are only the RUNPATH.** Strata's build runs `patchelf --set-rpath $ORIGIN` over the dist's files,
  `llama.cpp-rocm` ships them unmodified. `patchelf --set-rpath '$ORIGIN'` on a copy of each of llama.cpp's differing libraries
  gives Strata's sha256, for all 20 of them and for `libomp.so`, and the build ids agree where there is one. No library is at two versions.
- **The kernel stores are the same files**: all 2,586 files of `engine/rocblas/library` and `engine/hipblaslt/library` are
  byte-identical to the file at the same path in `llama.cpp-rocm`, which holds 1,536 more (architectures Strata is not built for:
  gfx1010 to 1012, 1032 to 1036, 1152, 1153). The `.kpack` archives match too.
- **Only in Strata**: `libhiprtc.so.7`, `libhiprtc-builtins.so.7`. **Only in `llama.cpp-rocm`**: the two rocprofiler SDK
  libraries and `librocm_sysdeps_dw.so.1`. `libomp.so` is in the `llama.cpp` package (the CPU backends link it) and in Strata.
- **CUDA and Vulkan**: one copy of each library, in `llama.cpp-cuda` and `llama.cpp-vulkan`. `strata-cuda` has never been built, and
  Strata has no Vulkan backend.
- **Repeats inside `strata-hip`**, among `engine/` and the four shapes: comgr 677 MB, rocroller 467 MB, rocSOLVER 68 MB,
  rocBLAS 56 MB, HIP 26 MB, HSA 20 MB, and two whole extra copies of the kernel stores (659 MB each) and one of `engine/kpack`
  (49 MB). About 5,600 files. The engine programs differ per shape and are not repeats.

What each stage gives (package sizes for the changed ones are estimates: `tar` of the files through `xz -6`, which gives 886 MB for
the ROCm set against the real package's 892 MB; `.rpm` not measured, same compressor):

| | Today | After GS1 | After GS4 |
| --- | --- | --- | --- |
| `strata-hip` download | 2,098 MB | about 946 MB | about 249 MB |
| ROCm runtime download | 892 MB | 892 MB | about 886 MB, shared |
| Both engines, download | 2,990 MB | about 1,838 MB | about 1,135 MB |
| Both engines, installed | 7,950 MB | 5,212 MB | about 3,858 MB |
| A node with Strata only, download | 2,098 MB | about 946 MB | about 1,135 MB |
| A Strata upgrade on the same ROCm | 2,098 MB | about 946 MB | about 249 MB |

GS1 also gives the release room: GitHub takes a file only under 2 GiB
([About releases](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases)); 0.2.36.1 was over
(2,151,234,572 bytes) and 0.2.38 is 50 MB under.

### How each engine finds its libraries (read 2026-12-23)

- llama.cpp: an absolute RUNPATH, `/usr/lib/private-ai:/usr/lib/private-ai/lib:/usr/lib/private-ai/lib/llvm/lib`
  (`xtask/src/linux/package.rs` `RUNPATH`); the dist's tree is mirrored under `lib/`, and `.kpack/` sits beside `lib/`.
- Strata: RUNPATH `$ORIGIN` on every program and library, each engine folder flat, the kernel stores in its `rocblas/library` and
  `hipblaslt/library`; the manager starts the program by path with `ROCM_KPACK_PATH=/opt/strata/hip`
  (`crates/manager/src/manager.rs`, `strata_instance_launch`) and sets no `LD_LIBRARY_PATH`.
- A RUNPATH serves only the file that carries it, not its dependencies' own dependencies
  ([ld.so(8)](https://man7.org/linux/man-pages/man8/ld.so.8.html)), so every shared library must find its neighbours itself.
- Strata's own component check (`terminal/strata_control/engine_component.py` `verify`, v0.2.38) refuses a file that is a symlink or
  resolves outside its folder, and checks size and sha256 against `engine-component.json` (the shapes have one). Our start does
  not reach it: it runs for a `component:` reference, and the manager's render writes a path (`strata_cfg.rs`). Strata's updater
  itself hard-links equal files between engine folders (`updater.py` `dedupe_engine_files`).

### Stage 1: options inside `strata-hip`

| Option | Cost and risk |
| --- | --- |
| **(a) Hard links to one inode, where size, mode and sha256 match (chosen)** | None for a program: every path is a regular file, `$ORIGIN` and `engine-component.json` stay true. Both formats store the bytes once: checked with a small `.deb` and `.rpm` (`dpkg-deb`, `rpmbuild` with this project's compressor) holding one 3 MB file twice, each 3.0 MB, two links after unpacking. A copy to another disk without `cp -a` grows back. |
| (b) Symlinks to `engine/`'s copy | Same size; breaks Strata's check above. Rejected. |
| (c) A bigger compression window (xz has 8 MiB at level 6, the repeats are hundreds of MB apart) | Smaller download only, slower to unpack, more memory on the target; the disk stays at 6 GB. Rejected. |

The link pass runs last on the staged tree, after every file is written and its mode set: a later in-place write would change every
copy at once. It covers `engine/` and `shapes/` only (the Terminal repeats 24 KB) and takes any regular, non-empty file, not a list of
library names, so a new shape is covered without an edit. Nothing at run time can write the shared inode: the files are root's, the
engine runs as `private-ai`.

### Stage 2: options across the engines

| Option | Cost and risk |
| --- | --- |
| (a) Stop after GS1 | 1,354 MB stay double on a node with both engines, and each Strata upgrade carries 697 MB of unchanged ROCm. No risk. The fallback. |
| (b) `strata-hip` depends on `llama.cpp-rocm` and links into `/usr/lib/private-ai/lib` | No new package, but `llama.cpp` breaks every `llama.cpp-rocm` but the exact version it was built with, so a new ROCm for llama.cpp would hold back or remove Strata until a full Strata build. This is why "Strata as the second engine" (4) rejected sharing. Rejected again. |
| **(c) A runtime package with the dist version in its name (chosen)** | `private-ai-rocm-10.2.0` and `private-ai-rocm-10.3.0` install side by side, so each engine moves alone: one copy while both are on the same dist, two while they differ. Costs one more package per format and a link layer in two packages. |
| (d) No links: the shared folder in Strata's RUNPATH, or `LD_LIBRARY_PATH` in the unit | Strata's `package_engine.py` refuses a RUNPATH that is not `$ORIGIN`, and patching after it falsifies the manifests; the variable reaches every child, the Terminal's own Python included, and a start by hand lacks it. Rejected. |

**One ROCm version for both engines** is true today and proved above by the bytes, not by the version number. It is not a rule:
`xtask configure` gives both parts the newest dist, and when one engine is rebuilt first the two simply depend on different runtime
packages. ROCm versions are never mixed in one process.

**The runtime package** `private-ai-rocm-<dist>`, version a counter from 1 (raised when its file set changes for the same dist):

- Files under `/usr/lib/private-ai/rocm/<dist>/`: `lib/` mirrors the dist's `lib/` as `llama.cpp-rocm` does today, `.kpack/` beside it.
  The bytes are AMD's, unpatched. The set is the union of the two engines': today's `llama.cpp-rocm` files plus the two hiprtc
  libraries. The set and architectures come from one function of the dist and the llama.cpp part's `gpu_targets`, which must
  contain Strata's (they do; the package phase stops when they do not).
- `libomp.so` stays out: it is the compiler's runtime, `llama.cpp` needs it with no ROCm installed. Its 1.2 MB in Strata is
  the one accepted repeat.
- No maintainer script, no service, no `Replaces` or `Breaks`: it owns only new paths.
- It carries the licence text of each library it holds; `llama.cpp-rocm` and `strata-hip` list only what they still carry. A
  library with no known licence stops the package, as now. Strata's own `engine/licenses/` stays, upstream's manifests list it.

**`llama.cpp-rocm`** keeps its name, its place in `Recommends`, its version file and every path, and becomes one symlink per file into the
runtime, `Depends: private-ai-rocm-<dist> (>= <n>)`. `llama.cpp`'s RUNPATH does not change. The package needs a revision now:
`<dist>+pai<n>`, first `10.2.0+pai1` (the `.rpm` 10.2.0-pai1). The installed `llama.cpp` breaks any version above `10.2.0`, so it
goes to `+pai5`, whose `Breaks` and `Recommends` name the new one; apt takes the three in one transaction.

**`strata-hip`** keeps every path too: each library, kernel file and `.kpack` archive that the runtime holds becomes a symlink, the rest stays
(hard-linked where repeated). `Depends: strata (= same), private-ai-rocm-<dist> (>= <n>)`.

**A link per file, never a linked folder.** dpkg and rpm replace a file by a link, but not a folder by a link without a script
([dpkg-maintscript-helper(1)](https://man7.org/linux/man-pages/man1/dpkg-maintscript-helper.1.html), `dir_to_symlink`). It also makes the
way back plain: installing the previous packages puts the files back.

**Why the loader accepts it.** `$ORIGIN` is the folder of the path the library was opened by, the link's, not the file's (checked with two
small libraries on glibc 2.43; `dladdr` gives the link's path too). Checked with the real files: a flat folder of links to
`/usr/lib/private-ai/lib` beside a copy of each of Strata's GPU programs, all four shapes included; `ldd` resolves every ROCm library
inside that folder, none missing. What `ldd` cannot show is the kernel stores and `.kpack` archives, opened at run time: GS2.

**What fails closed.** The package phase compares each file it turns into a link with the file it would have shipped: equal bytes, or
equal once a copy of the runtime's has RUNPATH `$ORIGIN`; anything else stops the package and names the file. A missing runtime is
refused by the package manager at install; forced past it, the engine fails at start with the loader's own message in the journal.

**The known debt**: the shapes' manifests list files that are now links, so Strata's own `verify` calls them broken (`strata components`,
not our start). If a later Strata checks a path start too, its start fails, loudly, on the first load after that upgrade; the way
back is to package the shapes with their files again (one switch in the package phase, GS1's links still there).

**Trust.** Nothing crosses a new boundary: root-owned files from our own packages, read by `private-ai`. One file now serves both
engines, so a bad runtime package breaks both at their next start instead of one; running engines keep the files they opened.

### Upgrades

- Strata alone: a new `strata-hip` on the same dist, nothing of llama.cpp moves.
- llama.cpp alone to a new ROCm: `private-ai-rocm-<new>` comes in, `strata-hip` keeps the old one.
- When no package needs an old runtime it is left for `apt autoremove`; `xtask install` marks the runtime as automatically installed
  (`apt-mark auto`), since a file named on apt's command line counts as asked for by hand.
- A running engine is not touched by files replaced under it, as today; what restarts instances at a llama.cpp upgrade is unchanged.

### Windows and macOS: not part of it

Windows has one engine with runtimes, llama.cpp's MSI, everything flat in `bin\`, one copy (`installer/AGENTS.md`); Strata there is
not built (`PLAN.md` step 38, S10); its MSI (S10f) would carry upstream's own runtime files. macOS has only the Vulkan runtime and no Strata.

### Slices

| Slice | Files | Tests, no GPU | Outcome and saving | Needs a real load |
| --- | --- | --- | --- | --- |
| GS1: repeats inside `strata-hip` as hard links | `xtask/src/linux/package_strata.rs` (the last step of `stage_backend`), `REVISION` 2 in `xtask/src/common/strata_package.rs`, their test files | On a small scratch tree: equal files end on one inode; a different byte, a different mode, an empty file, a symlink and a file under `terminal/` are left alone. A small `.deb` and `.rpm` list a hard link. An install over the previous small package into a scratch root (`dpkg --root`) gives one inode | No repeated content under `/opt/strata/hip/{engine,shapes}` (count inodes against hashes); `du` about 3.4 GB; `dpkg --verify strata-hip` clean. Saves about 1,152 MB of download, 2,738 MB of disk | One start of a default-shape and of one shape instance after the install, one request each |
| GS2: the check that decides stage 2, no code | none | none | Scratch copies of the engine folders, runtime files as links, one with `strace -e openat` or the maps read: each engine serves a prompt of a few thousand tokens, on one card and on two (RCCL), and opens its kernel files. llama.cpp the same through a scratch `lib/` | All of it, on the user's go-ahead. Run with `LD_LIBRARY_PATH` unset: this machine's login shell points it at TheRock, which hides a missing link |
| GS3: `private-ai-rocm-<dist>`, `llama.cpp-rocm` as links, `llama.cpp` +pai5 | new `xtask/src/common/rocm_runtime.rs` (the file set, the link plan, the comparison), `package.rs`, `components.rs`, `install.rs`, `licenses.rs`, the release skill | A fake dist gives the file set and the links; a file that differs beyond its RUNPATH stops the package; control and spec texts (names, `Depends`, `Breaks`); the old small package replaced by the new in a scratch root, and back | `llama.cpp-rocm` holds no library; the versions page unchanged. No saving alone | A ROCm model on `llama.cpp@<id>`, one card and `split-mode tensor` |
| GS4: `strata-hip` links to the runtime | `package_strata.rs`, `strata_package.rs` (`REVISION`, `Depends`), `install.rs` | The link plan on a scratch tree; Strata's targets outside the runtime's stop the package; a different dist gives a `Depends` on that dist's runtime | No ROCm library file with the same content at two inodes on the node, `libomp.so` aside. Saves about 697 MB more of download, 1,354 MB of disk | All shapes this node runs, long prompt included |
| GS5: docs | `docs/build-packaging.md`, `docs/build-compiling.md` | `docs-site --check` | Real sizes before and after | none |

GS3 also drops a stale payload found while measuring: the `llama.cpp` package ships the libraries of earlier releases left in the
build's `bin/` (`libllama*.so.1.1.0`, `.1.1.1`, `libggml*.so.1.1.1`, `.1.2.0` and `libmtmd*`, 28 MB installed), used by no link. The stage
takes a versioned library only when a link in `bin/` points at it.

### Choices the user may reverse

1. Stage 2 at all. Recommended: yes, if GS2 passes, since it is what was asked and Strata's frequent upgrades gain most. Against it: a
   node with Strata alone downloads about 189 MB more than after GS1, and the debt above. Saying no closes step 43 at GS1, and its
   "Done when" becomes "no file is stored twice inside a package".
2. The runtime's architectures: llama.cpp's twenty (recommended, one package) rather than one runtime per engine's list.
3. CUDA waits for the first `strata-cuda` build, then takes the same shape (`private-ai-cuda-<dist>`).

## Part 2: the director (`PLAN.md` step 14, R13)

The user's words (2026-11-15): "Ci potrebbe essere un componente super partes tipo un supermanager,
installato su un server differente che può governare differenti manager. Se il bff si connette a questo
gli viene offerta anche la gestione dei nodi." Status: **accepted** by the user on 2026-11-15, who
answered the four questions at the end with the recommended option each. Renamed **the director**
(user, 2026-11-21); the links were revised the same day to a private CA
("Identity and joining"). Revised again on 2026-11-22 (user): one codebase and one binary, the director
being **a separate instance of `pai-manager` with another role**, not a crate or binary of its own:
"intendo tenere unito il codice ma il director è un'istanza separata del manager con un ruolo diverso",
and "se un manager viene promosso a director può connettersi ai manager invece che al servizio" ("One
binary, two roles").

### Decision summary

1. **A separate service of the same binary**: `pai-manager director`, the unit
   `private-ai-director.service` under its own unprivileged account `private-ai-director`, holding the
   node registry and the one key the nodes trust in its own state directory. It runs no engine and
   checks no content: each node's manager stays the authority over its machine. It never runs inside
   the node's manager process (root or LocalSystem today, its own unprivileged account once "The node's
   manager without root or LocalSystem" is built): the role is the subcommand the unit starts, and a
   director started as root refuses to run.
2. **Nodes are managers.** The director speaks to each node's `pai-manager` with **the existing
   manager protocol over TLS 1.3 with mutual authentication**, every certificate issued by **a
   private CA the director holds** (90-day leaves, renewed by the nodes from 30 days before expiry; revoked by refused renewal and
   a deny list). No new protocol, no public CA, no D-Bus off the machine.
3. **A node joins by a one-time code** its own administrator creates, carrying the node's key
   fingerprint and a secret; the node sends a CSR bound to the code and receives its certificate and
   the CA.
4. **Rights are delegated, not mapped**: joining a node grants the director `control` and
   `configure` on it; the director admits only its local bff, which vouches for a signed-in `pai`
   member of the director's machine. Each forwarded call names that person for the node's log.
   Per-node rights and a central identity wait.
5. **The bff gains a hub mode** (`bff.ini`), where it talks to the director instead of the local
   manager and the API grows a node prefix; the local mode stays as it is. Step 17's entry copy (Part 1,
   "Copy another model entry's settings when adding a model") lists this node's entries until hub mode,
   then every joined node's entries through the node prefix (`/api/nodes/<node>/api/profiles/instance`),
   the copy written to the target node's manager, which stays the authority and runs its own checks
   (decision 1); the verb joins the director's forward list when hub mode is built.
6. **Nodes never depend on the director**: their instances, boot settings and local clients work
   with it down or gone.
7. **A node is promoted, not reinstalled** (user, 2026-11-22): `-core` ships the director's unit
   disabled; `pai node promote` on a node enables it, joins that machine's own manager to it over
   loopback TLS like any other node, and switches the local bff to hub mode; `pai node demote` undoes
   the switch and stops the director, keeping its state.
8. **No node manager runs as root or LocalSystem** (user, 2026-11-22; accepted the same day): its own account on
   each OS, polkit or per-service DACLs scoped to the instances, and a small privileged helper keeping
   only what cannot be delegated (a password check on Linux, boot on and off, service creation on
   Windows), all before the manager listens on the network.
9. **Scope: PAI's components on every enrolled host** (user, 2026-12-04): the director governs not only the
   instances but every PAI module of each enrolled host, the web UI (`private-ai-bff`), the gateway and the
   manager's node settings ("Settings for PAI's own components" in Part 1, which keeps each manager to its own
   machine). Its open questions, answered below (user, 2026-12-04): (a) whether the director forwards the
   node's `NodeSettings`/`SetNodeSetting`/`SetGatewayEnabled` unchanged or pushes node settings as verbs of its
   own (13f's "Waiting until asked" line), and which wins when a node's administrator changes one locally;
   (b) how a gateway on a host with no manager enrolls: its own certificate already reaches the director as a
   source (GW, "Gateway to the director"), but its unit and `gateway.ini` have no manager to act on them, so
   the director either cannot manage it or needs an agent there; (c) moving a remote bff's address without
   cutting the hub's own session to it.

   **Decided (user, 2026-12-04): option A for each of (a), (b) and (c); the other options are kept as rejected.** Each reuses what Part 2 already
   designs: the node's manager as the authority over its machine (decision 1), the forwarded call with its
   principal and signed record ("Signed records"), delegated `configure` (slice 4), and "nodes never depend on
   the director" (decision 6).

   *(a) Node settings: forward, or the director's own verbs; who wins.*

   | Option | Cost | Risk | Verdict |
   | --- | --- | --- | --- |
   | **A. Forward 13f's verbs unchanged**: the director forwards `NodeSettings`, `SetNodeSettingAs`, `SetGatewayEnabledAs` to the node like any instance call; the hub serves `/api/nodes/{node}/settings...` with 13f's bodies | No new verb; three methods on the director's forward list; the node's Authority admits the director peer for them as for every `configure` (slice 4); the hub's routes are the node prefix over 13f's | None new: every check stays where its facts are (the probe binds on the node, the folder exists on the node, the ports are the node's record), and a compromised director gains nothing beyond "act on every joined node as an administrator" | **Chosen** (user, 2026-12-04) |
   | B. Desired node settings held by the director and pushed (`SetNodeSettings`, reconciled like profiles) | A per-node record in the director, a reconcile loop, a drift state in the hub, new verbs | Node settings are machine facts (an IP, a path, a range beside the node's instances), so a fleet value is refused per node anyway and the record becomes a per-node copy: the director caching a node's files as truth, which the role table forbids; a re-apply after a local change fights the node's own administrator | Rejected (user, 2026-12-04) |
   | C. A plus a fan-out in the hub ("apply to these nodes"): A's call sent to each node with its own `expected` | Only the hub's page; no state | None beyond A | Not taken (user, 2026-12-04); can come later on top of A, if asked |

   **Who wins under A: the node's file, always; the last accepted write.** Both writers (a local `pai` member,
   or the director for a hub user) reach the same manager, under its `writing` mutex, with 13f's `expected`
   compare: a page read before the other change is refused `Changed` (409 in the hub), so nobody overwrites
   blind, and the director holds no value it could re-apply. This is the profiles' rule too: a profile edited on
   a node after a push keeps the edit and reads as its own (`node/id`, "Where its configuration comes from")
   until an administrator pushes again; the director never acts on its own ("It never restarts on its own").
   The node's action record shows who did each (the local account, or `alice@<director>` with the signature).
   Offline nodes: the call answers `node-unavailable` and nothing is queued (no desired state to converge).
   13f's "Waiting until asked" line now says the director forwards these verbs.
   Slices: S1, the forward list and the director-peer gate for the three verbs (done when: a hub call changes
   the node's file, recorded with principal and signature; a stale `expected` is `Changed` through the
   director; a node whose `Version` lacks protocol 9 answers `node-incompatible` with nothing sent); S2, the
   hub routes over the node seam (done when: 13f's bff tests pass under the node prefix against a fake
   director); S3, the node-scoped Settings pages (designer's brief first).

   *(b) A gateway on a host with no manager.* What changes day to day (keys, backends, options) is already the
   director's: the enrolled gateway pulls its whole answer from 23602. Left are its bootstrap (`gateway.ini`
   `Listen`, `Source`, the director's address) and its unit (on, off).

   | Option | Cost | Risk | Verdict |
   | --- | --- | --- | --- |
   | **A. Not managed beyond its data plane; full management by installing `-core` there** (a host the director should fully govern runs a manager, which is the agent decision 2 already names: it joins as a node with no instance, and (a)'s forwarded `gateway.listen` and `SetGatewayEnabled` act on the gateway) | No code. The director's registry lists enrolled gateways read only: its last pull, its version (sent with each pull), its certificate's expiry. A fully managed host carries `-core`, which requires the engine package (`xtask/src/linux/package.rs` `depends_on_llama`), and two joins (the node and the gateway, each its own key and code) | Without `-core`: the address and the switch stay with the host's administrator (`systemctl`, the file), as any bootstrap. With it: the manager's listener and the helper on the client-facing host, the same code as on every node | **Chosen** (user, 2026-12-04) |
   | B. The gateway as its own agent: the director's answer gains `listen` and `serving`; the gateway binds the new address before dropping the old one and closes its client port when `serving` is false, reporting a failed bind in its next pull | A director record per gateway, live rebind and a report field in the gateway, a precedence rule against `gateway.ini` | Two sources for one `Listen` (the file and the director; on a host with a manager, three); the probe that 13f runs in the manager moves into the gateway; "off" is not the unit's off (the process keeps pulling) | Rejected (user, 2026-12-04) |
   | C. A small agent package (a unit and a fixed verb set for the gateway alone) | A new package, account, listener and trusted caller kind | The node agent the transport section rejected ("Who listens"), for one unit | Rejected (user, 2026-12-04) |

   Slice (with GW's step 14 slice): S4, the gateway's registry rows and `GET /api/gateways` in the hub (done
   when: an enrolled gateway's pull updates its last pull and version; a denied one reads `removed`). Docs: "a
   fully managed gateway host runs `-core` and `-gateway`".

   *(c) Moving a remote bff.* In this design the hub holds no session to a remote bff: the browser signs in on
   the hub's own bff, which calls the director over its socket, which calls the node's manager on 23603. A
   node's bff is on no hop, so moving it cuts only the sessions open on that node's own web UI. What is left: the
   link the answer gives, and the hub's own machine.

   | Option | Cost | Risk | Verdict |
   | --- | --- | --- | --- |
   | **A. Forward `web.listen` as (a), the node's manager running 13f's move unchanged** (probe, write, answer, 2 s grace, restart); the link built by the director from the node's registry address, not the browser's `Host`: the new IP literal when the address names one, the registry address with the new port for the wildcard, and for a loopback address no link but "only on that machine" (the hub's confirmation says so: designer) | A variant of NS5's url builder and the node's name in the answer; no verb | A new bff that fails to bind is fixed from the hub: the node's manager does not depend on its bff, so another forwarded `web.listen` restores it (a better way back than 13f's local one). The hub's own machine is its local node joined over loopback: moving its bff is NS5 itself, the hub's session ends and the link shows, as on one machine | **Chosen** (user, 2026-12-04) |
   | B. `web.listen` local only: the hub shows it read only and refuses the forward (`node-setting-local-only`) | One refusal | Simplest; leaves the web UI outside the director's scope, against decision 9 | Rejected (user, 2026-12-04) |
   | C. Sessions that survive a restart (the bff persists them, 0600): a cookie is sent to every port of its host ([RFC 6265 section 8.5](https://www.rfc-editor.org/rfc/rfc6265#section-8.5): "Cookies do not provide isolation by port"), so a wildcard move of the hub's own bff would keep the session | A state file for the bff, which today writes none; session secrets at rest | Helps only the hub's own machine and only when the host name stays; 13f already accepted signing in again | Rejected (user, 2026-12-04) |

   Slice: S5, the hub's url from the registry address (done when: a wildcard move answers the node's
   registry address with the new port, an IP move the IP literal, a loopback move no url; the hub's session
   is untouched for a remote node, a fake director recording the forward).

   User decisions (2026-12-04): (a) forward, the node's file winning; (b) manager-less gateways managed in
   their data plane only, full management by installing `-core` on that host; (c) remote moves forwarded, the
   link built from the registry address.

### Role and boundaries

| | Manager (on each node) | Director | bff |
| --- | --- | --- | --- |
| Runs as | `pai-manager serve`, unit `private-ai-manager.service`, root today, `private-ai-manager` as accepted (Windows: the service `private-ai-manager`, LocalSystem today, `NT SERVICE\private-ai-manager` as accepted) | `pai-manager director`, unit `private-ai-director.service`, the system user `private-ai-director` (Windows: later) | `pai-bff`, unit `private-ai-bff.service`, the system user `private-ai-bff` |
| Owns | The instances, their files, the checks, local authorization | The node registry (name, address, certificate serial and expiry), the CA and its keys, the deny list, the join and renewals, fan-out with per-node timeouts | Web sessions, the HTTP API, the web UI |
| Never | Knows the director's users; accepts a password from off the machine | Caches a node's files as truth; runs checks; starts engines; sees passwords | Holds the node key; reaches a node directly |
| Talks to | systemd / SCM; local callers; the enrolled director over TLS | Nodes over TLS; its local bff over a local socket | The local manager (local mode) or the director (hub mode) |

The director is separate from the bff (rather than a "hub mode" holding the registry inside the
bff) for one security reason and one operational one: the browser-facing process never holds the key
every node trusts, so a compromised bff can act only while it is compromised and only as a signed-in
session could, and cannot carry the key away; and the director can be restarted, upgraded or
backed up without the web service. Cost: a third local service and a small local interface. The same
two reasons keep it out of the node's manager process: the process facing the network with the fleet's
key is not root, and a fault in the director (a parser, the store's HTTP) cannot take the machine's own
instances with it. One binary changes neither: what separates them is the process, its account and its
files, not the crate.

### One binary, two roles (user, 2026-11-22)

**What stays from the accepted design.** The director is its own process, unit and account
(`private-ai-director`), with its own state (`/var/lib/private-ai-director/`: the CA key 0600 in a 0700
directory, the registry, the deny list, the store) that no other account reads; the node's manager
never opens that directory and never holds the CA key; the machine's own manager stays a node and joins
its director over TLS like any other (loopback, one code path); nodes never depend on the director.
**What moves**: the code, from a planned crate `pai-director` into `crates/manager` as a role of
`pai-manager`; the packaging, from a planned package `private-ai-framework-director` into `-core`.
**What is removed**: the separate binary and package.

**How the role is chosen.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. A subcommand, `pai-manager director`**, beside `serve`, `run-instance`, `save-slots` (`crates/manager/src/manager.rs` `parse_args`) | One arm in `parse_args`, one unit | None new: the role is fixed by the unit's `ExecStart=`, before any file is read | **Chosen**: the pattern the binary already has (`run-instance` is already the same binary under another account) |
| B. A flag, `pai-manager serve --role director` | The same, plus a flag parser for one value | `serve` grows two meanings; a drop-in that edits arguments flips roles | No gain over A |
| C. A key in a config file (`[Manager] Role = director`) read by `serve` | A file to own and a reload path | The role would follow a writable file: one write and the root process takes the director's role (the CA key in a root process, against the reasons above) | Rejected |

Fail closed at start: `pai-manager director` exits with an error when its effective uid is 0 (Windows,
when later: when its token is LocalSystem), and `serve` never reads the director's state directory, so
neither process can be made to take the other's role by a unit drop-in alone. Unit and names:

| | Linux | Windows (later: the director is Linux only at first, answer 4) |
| --- | --- | --- |
| Service | `private-ai-director.service`, `ExecStart=/usr/libexec/private-ai/pai-manager director` | `private-ai-director`, `pai-manager.exe director`, manual start |
| Account | `User=private-ai-director` (a static sysusers entry, preference: a stable owner of the CA key across restarts and backups, as for the bff), hardened like the bff (`ProtectSystem=strict`, `NoNewPrivileges=`, no capabilities) | the virtual account `NT SERVICE\private-ai-director` |
| State | `StateDirectory=private-ai-director`, `StateDirectoryMode=0700` | `%ProgramData%\private-ai-director\`, SYSTEM and the virtual account only |
| Local interface | `RuntimeDirectory=private-ai-director`, the socket `director.sock` mode 0660 group `private-ai-bff` | a named pipe `\\.\pipe\private-ai-director`, ACL the bff's account and SYSTEM |
| Listeners | the store and renewal listener, 23602 | the same |

**Packaging.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. `-core` ships the director's unit disabled** (no preset, no enable in the postinst) and its sysusers entry | Every node carries one unit file and one idle system account | Nothing runs and nothing listens until a promote; the account owns nothing until then | **Chosen**: the binary is in `-core` anyway, and "promote" then needs no package install, only a `configure` call |
| B. A package `private-ai-framework-director` with only the unit and the sysusers entry | A fifth package, its version tied to `-core` | Promote becomes an install (an action with real effects, run by the user); a package mismatch is one more skew | Only if the user wants no director account on plain nodes |

**Promote.** `pai node promote [--name <node>]` (and the same in the web UI later), a `configure` call to the
local manager (a `pai` member, polkit `auth_self_keep` as for any `configure`), which, in order,
each step idempotent so a failed promote is resumed by running it again:

1. enables `private-ai-director.service` (through the helper's `SetDirector` once the manager is
   unprivileged) and starts it; at its first start the director creates the CA,
   its own leaf and the signer (the profile above) and opens its socket;
2. enables the node's own listener on `127.0.0.1:23603` when it is not already enabled (`pai node enable`'s
   key and join code, kept in the manager's memory, never printed);
3. enrols itself: `AddNode{name, 127.0.0.1:23603, code}` on the director's socket, with the promoting
   user as principal; the director dials the node and runs the join exactly as for a remote node. The
   name defaults to the host name held to the registry rule;
4. writes `Director = true` into `bff.ini` (`/etc/private-ai/`, the manager's configuration directory)
   and restarts `private-ai-bff.service`, last, so the web UI never shows a hub without its own node.

A machine already joined to another director is refused (`node-has-director`: one director per node);
`pai node leave` first.

**Demote.** `pai node demote` (`configure`): writes `Director = false` and restarts the bff first (the web
UI goes back to the local machine), then stops and disables the director. The director's state is kept,
so a later promote restores the same CA and every node stays joined; the local node stays joined too
(`pai node leave` forgets it). Deleting the state, which makes every node join again, is a manual act on
the director's machine, not an option of demote (preference: no one-word command that unjoins a fleet).
Moving the director to another machine is `ca export` there, promote and `ca import` here.

**Who may call the director's socket.** The bff's uid (each call naming a session's principal) and
the manager's (for promote: uid 0 today, `private-ai-manager` once the manager drops root; root already
reads the CA key, so admitting it adds no power), both by `SO_PEERCRED`; everyone else is refused before a
frame is parsed.

**What is shared and what is one role's** (all in `crates/manager`, plus the client in `pai-core`):

| Shared | Node only (`serve`) | Director only (`director`) |
| --- | --- | --- |
| The protocol: frames, methods, errors (`manager::pipe` and its dispatch), `pai_core::client::pipe::PipeClient`; the TLS configuration (TLS 1.3, ALPN, the name rules under `pai.invalid`, the certificate profile checks); the signed-record format (built by the director, verified by the node) | The listener on 23603 and its caller kind, the join responder, the key and CSR, renewal as a client, the Authority, systemd and the SCM, the store's pull client | The CA, issuing and the deny list (CRL), the registry, the fan-out with per-node timeouts, the local socket, the renewal and store listener on 23602, the signer |

A module boundary (`manager::director`) keeps the director's code apart; the node's code never calls it.
Cost of one binary, accepted: the node's binary carries the director's code and its crates (rcgen's
issuing half, the store's HTTP server), a larger binary on every node; its security effect is nil, since
code a process never runs grants nothing, and the keys stay where the accounts put them.

### The node's manager without root or LocalSystem (user, 2026-11-22): accepted (user, 2026-11-22)

The user's words (2026-11-22): the node's manager should not run as root nor as LocalSystem, "lo farei
sia per Linux che per Windows", before the manager opens to the network (slice 2 below). Status:
**accepted** by the user on 2026-11-22, the defaults taken, not built (the manager's unit has no `User=`
and no helper ships: `xtask/src/linux/system_files.rs`). "No migration" was decided when nothing had been
released; 2.99.1 to 2.99.5 have shipped since, so P2 and P6 must change the owner of an existing
`/etc/llama.cpp`, `/etc/private-ai` and the Windows `config\` folders on upgrade (open point, below).

**Why it runs privileged today, and what each reason becomes.** The reasons are the unit's
(`xtask/src/linux/system_files.rs` `manager_unit` and its test) and the calls the code makes
(`crates/manager/src/manager/dbus.rs`, `accounts.rs`, `windows/scm.rs`, `windows/logon.rs`):

| What needs privilege today | Linux | Windows |
| --- | --- | --- |
| Write the instance files and `bff.ini` | `/etc/llama.cpp` and `/etc/private-ai` owned by the manager's account (below) | `%ProgramData%\llama.cpp\config\` and `%ProgramData%\private-ai\config\` granted to the manager's service SID |
| Start, stop, restart, reset an instance | polkit rule on `manage-units` for `llama.cpp@*.service` only (below) | per-service DACL on `llama.cpp_<id>`: start, stop, query |
| Enable or disable an instance at boot | **the helper** (no polkit detail exists for it, below) | **the helper** (`SERVICE_CHANGE_CONFIG` is admin-equivalent, below) |
| Create and delete an instance service | nothing: a template unit `llama.cpp@.service` needs no creation | **the helper** (`SC_MANAGER_CREATE_SERVICE`, below) |
| Check a caller with polkit | the `org.freedesktop.policykit.owner` annotation on our two actions | nothing: the pipe client's token is read at identification level |
| Check another user's password (`Authenticate`) | **the helper** (pam_unix refuses it unprivileged, below) | stays in the manager: `LogonUserW` needs no privilege |
| Read model files at any path a `pai` member names | what the account can read: the instances' reach (below) | the same |

The instances keep their own accounts as they are (`private-ai` on Linux, `NT SERVICE\llama.cpp_<id>` on
Windows), and so does `run-instance`.

#### Linux

**The account.** A static system user `private-ai-manager` (sysusers.d in `-core`), member of
`private-ai` (to give the files it writes that group: chown(2), "the owner of a file may change the group
of the file to any group of which that owner is a member", as `service.rs` already does) and of `render`
and `video` (the Vulkan probe child, `vulkan_child.rs`). Static, not `DynamicUser=`, for the reason the bff
already records: dbus-daemon drops a dynamic user at Hello (the bff unit's comment in `system_files.rs`).

**The configuration directories.** systemd makes a `ConfigurationDirectory=` owned by root whatever
`User=` says (systemd.exec(5), quoted in the unit's test), so the manager can no longer write
`/etc/llama.cpp` or `/etc/private-ai` through it. `-core` ships tmpfiles.d lines
`d /etc/llama.cpp 0755 private-ai-manager private-ai -` and `d /etc/private-ai 0755 private-ai-manager
private-ai -` (tmpfiles.d(5): `d` adjusts the mode and ownership of an existing directory), the unit
dropping `ConfigurationDirectory=` for `ReadWritePaths=`. Files the engine package copied in as root stay
readable (group `private-ai`) and are replaced by rename, which needs only the directory. The node key
(`/etc/private-ai/node/`, slice 1) is created 0600 by `private-ai-manager`, not root.

**The instances' units: polkit details exist for start and stop, not for enable.** Since systemd 226 a
unit job sends polkit the unit name and the verb ([NEWS, "CHANGES WITH 226"](https://github.com/systemd/systemd/blob/main/NEWS):
"it will now add additional fields to the request, including unit name and desired operation"); the
current code passes `unit` and `verb` (`start`, `stop`, `restart`, `reset-failed`) for every unit job
(`src/core/dbus-unit.c`, `unit_polkit_details` in `src/core/unit.c`), read in a rule with
`action.lookup("unit")` ([polkit(8)](https://www.freedesktop.org/software/polkit/docs/latest/polkit.8.html)).
`EnableUnitFiles` and `DisableUnitFiles` need `manage-unit-files`
([org.freedesktop.systemd1(5)](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html), "Security"),
which systemd checks **with no details** (`bus_verify_manage_unit_files_async` passes `details = NULL`,
`src/core/dbus-util.c`), and `Reload` needs `reload-daemon`. So a rule can scope start and stop to
`llama.cpp@*.service`, but not enable. Granting `manage-unit-files` whole would let the account enable any
installed unit, among them `debug-shell.service`, a root shell on tty9
([systemd-debug-generator(8)](https://www.freedesktop.org/software/systemd/man/latest/systemd-debug-generator.html)):
root by another door, rejected. Every supported distribution ships systemd far past 226 (this machine: 259).
The rule `-core` ships beside `50-private-ai.rules`:

```js
polkit.addRule(function (action, subject) {
  if (action.id != "org.freedesktop.systemd1.manage-units" || subject.user != "private-ai-manager") return;
  var unit = action.lookup("unit"), verb = action.lookup("verb");
  var ok = /^llama\.cpp@[A-Za-z0-9_-]+\.service$/.test(unit)
    || unit == "private-ai-bff.service" || unit == "private-ai-director.service";
  if (ok && ["start", "stop", "restart", "reset-failed"].indexOf(verb) >= 0) return polkit.Result.YES;
});
```

(the instance id pattern to match `valid_instance_id`; the bff and the director for the promote).

**Checking its callers with polkit, unprivileged.** polkitd lets a caller check a subject of another
user only when the caller is uid 0 or is named in the action's `org.freedesktop.policykit.owner`
annotation (polkit(8): "If this annotation is not specified then only root can query whether a client
running as a different user is authorized for an action", "A typical use of this annotation is for a
daemon process that runs as a system user rather than root"; the code:
`may_identity_check_authorization`, `src/polkitbackend/polkitbackendinteractiveauthority.c`). Our
`org.privateai.manager.control` and `configure` gain
`<annotate key="org.freedesktop.policykit.owner">unix-user:private-ai-manager</annotate>`. The manager
passes no details (`dbus.rs` `PolkitAuthority::check`), so nothing else changes.

**The bus name.** The D-Bus policy's `<policy user="root"><allow own=...>` becomes
`<policy user="private-ai-manager">`; everyone may still send, polkit deciding per call.

**Authenticate: pam_unix cannot check another user's password unprivileged.** Unless built with the
non-default `pam_unix-try-getspnam` (`meson_options.txt`, default false), pam_unix hands a shadowed
account to `unix_chkpwd` (`modules/pam_unix/passverify.c`), and the helper, called by a non-root user for
another user's name, drops to the caller and fails (`unix_chkpwd.c`: "if the caller specifies the
username, verify that user matches it"), as the playbook's first fact already says
([linux-pam](https://github.com/linux-pam/linux-pam)). Options:

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. A root helper, socket-activated per call** | `pai-manager helper` (the same binary), `private-ai-helper.socket` (`ListenStream=/run/private-ai-helper.sock`, `SocketUser=root`, `SocketGroup=private-ai-manager`, `SocketMode=0660`, `Accept=yes`: [systemd.socket(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.socket.html)) and `private-ai-helper@.service` | Root code remains, but only a fixed verb set taking a validated id or a credential pair, one process per connection, nothing listening on the network, peer checked by `SO_PEERCRED` | **Recommended** |
| B. Membership in `shadow` and our own crypt check | No root process | Bypasses the PAM stack (faillock, account expiry, sssd); the account reads every hash for offline cracking | Rejected |
| C. Keep `Authenticate` and enable in a root manager | None | The requirement is not met | Rejected |

**The helper's verbs** (Linux): `Authenticate{user, password}` (the PAM `private-ai` service, as
`accounts.rs` today; the manager then reads the groups itself, which needs no privilege);
`SetBoot{id, on}` (`EnableUnitFiles` or `DisableUnitFiles` of `llama.cpp@<id>.service` and `Reload`, the
id held to `valid_instance_id`); `SetDirector{on}` (the same for `private-ai-director.service`, for
promote). Nothing else: no path, no unit name, no argument passes through. The unit: root, hardened
(`NoNewPrivileges=`, `ProtectSystem=strict`, `PrivateNetwork=yes`, `RestrictAddressFamilies=AF_UNIX`; the
capability set reduced to what the PAM stack reads, to be measured in the slice: `CAP_DAC_READ_SEARCH`
where `/etc/shadow` is mode 0000, unverified per distribution).

**The unit.** `User=private-ai-manager`, `Group=private-ai-manager`,
`SupplementaryGroups=private-ai render video`, `ReadWritePaths=/etc/llama.cpp /etc/private-ai`,
`StateDirectory=private-ai-manager` (now owned by the account, as the metrics design already assumes),
`Environment=HOME=/var/lib/private-ai` kept, and the bff's hardening (`ProtectSystem=strict`,
`ProtectHome=read-only` (file modes decide, as for the instances), `PrivateTmp=`, `NoNewPrivileges=`,
`CapabilityBoundingSet=` empty, `RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6` for slice 2's
listener), but not `PrivateDevices=` (the GPU probe).

**Model files.** The manager reads (GGUF header, scans) only what `private-ai-manager` may: the shared
folder `/var/lib/private-ai/models` (group `pai`, world readable), any world-readable path, and what group
`private-ai` reads. It can no longer read a file under a user's home that is not readable by others
(current Ubuntu and Fedora create homes not readable by others: unverified per release). Those files were
never usable anyway: the instance account `private-ai` cannot read them either, so the manager's reach
becomes the instances' reach. What the user does: keep models in the shared folder (the recommended
place), or grant read to the group `private-ai` on their own folder. The refusal is the existing
not-found or unreadable answer for that path.

Accepted limit, until this design lands (reviewer, 2026-12-17): the instance removal deletes the default state folder
`state/<id>` as root (`remove_instance`), unlinking a link in `<id>`'s place, but the engine's account `private-ai` owns
the state root, so a compromised engine could swap an ancestor (`state` itself) for a link that root's removal would
follow. The manager without root removes it as an account with no more reach than the engine's, which closes it; until
then it needs a compromised engine and a `pai` member's removal of a stopped instance.

#### Windows

**The account.** The virtual account `NT SERVICE\private-ai-manager` (the service's own SID, no
password, local; on a domain it reaches the network as the computer account:
[Service accounts](https://learn.microsoft.com/en-us/windows-server/identity/ad-ds/manage/understand-service-accounts)),
recommended over a (group) managed service account, which needs Active Directory, and over
`LocalService`, which every such service shares. The service's required privileges are set to none
beyond `SeChangeNotifyPrivilege`, which the SCM always keeps
([SERVICE_REQUIRED_PRIVILEGES_INFO](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_required_privileges_infow):
"the SCM will remove the privileges that are not required from the process token"), so the token drops
`SeImpersonatePrivilege`, which every SCM service holds through the Service group
([Impersonate a client after authentication](https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-10/security/threat-protection/security-policy-settings/impersonate-a-client-after-authentication))
and which Microsoft's own page names as an elevation path.

**The pipe and the token read.** The pipe's DACL (`PIPE_SDDL`) stays; the manager creates it as its
own account. Reading the client's token needs no privilege when the client connects at identification
level: impersonation is allowed when "the requested impersonation level of the token is less than
SecurityImpersonation" ([ImpersonateNamedPipeClient](https://learn.microsoft.com/en-us/windows/win32/api/namedpipeapi/nf-namedpipeapi-impersonatenamedpipeclient)),
and at `SecurityIdentification` "the server can get the identity and privileges of the client"
([Impersonation levels](https://learn.microsoft.com/en-us/windows/win32/secauthz/impersonation-levels),
which also says the client chooses it in `CreateFile`; impersonation is the default). So `PipeClient`
opens the pipe with `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`; a client that does not is refused
(fail closed: a failed `ImpersonateNamedPipeClient` or a token above identification level answers
nothing). `pai` membership by name (`NetUserGetLocalGroups`) works for any authenticated caller on a
workstation or member server ([NetUserGetLocalGroups](https://learn.microsoft.com/en-us/windows/win32/api/lmaccess/nf-lmaccess-netusergetlocalgroups),
Remarks), and `LogonUserW` needs no privilege: "The SE_TCB_NAME privilege is not required for this
function unless you are logging onto a Passport account" ([LogonUserW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-logonuserw)).

**The instance services.** By default only Administrators may create services or change a service's
configuration, and `SERVICE_CHANGE_CONFIG` "grants the caller the right to change the executable file
that the system runs, it should be granted only to administrators"
([Service security and access rights](https://learn.microsoft.com/en-us/windows/win32/services/service-security-and-access-rights));
`DeleteService` needs `DELETE`. The manager creates and deletes `llama.cpp_<id>` (`windows/scm.rs`) and
changes its start type for boot. Options:

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| A. Grant the manager `SC_MANAGER_CREATE_SERVICE` on the SCM's descriptor (settable since Server 2003 SP1, same page) | One descriptor change at install | Whoever creates a service chooses its binary and account, LocalSystem included: the manager would be SYSTEM-equivalent | Rejected |
| **B. A small LocalSystem helper**: `pai-manager helper` as the service `private-ai-helper`, a pipe whose DACL admits only the manager's service SID | One more service in the framework's MSI | Root-equivalent code remains, but with a fixed verb set taking only a validated id; it builds the whole service spec itself (binary from `HKLM\Software\private-ai` `InstallDir`, account `NT SERVICE\llama.cpp_<id>`, `run-instance <id>`) | **Recommended**, the Linux helper's twin |
| C. Services pre-created by the MSI (fixed slots) | No runtime creation | Instance ids are user-chosen and name the service, its account and its log; slots break all three | Rejected |
| D. Instances created only by the MSI | No helper | Removes the web UI's instance creation (`POST /api/instances`) | Rejected |

**The helper's verbs** (Windows): `Ensure{id}` (create `llama.cpp_<id>` or repair it to the fixed spec,
with its DACL: SYSTEM and Administrators as by default, plus the manager's SID with start, stop, query
status, query config, interrogate, read control; never change config, `WRITE_DAC` or delete);
`Delete{id}`; `SetBoot{id, on}` (the start type only). Running or not: auto start and idle on its pipe
(preference: no service DACL for the manager to start it on demand, whose WiX expression is to be
confirmed); a demand start can come later.

**The folders.** `%ProgramData%\llama.cpp\config\` and `%ProgramData%\private-ai\config\` add the
manager's service SID with modify (both MSIs; service SIDs are computed from the service name, so the
engine's MSI can name it as it names `S-1-5-80-0` today); `%ProgramData%\private-ai\node\` (slice 1)
grants SYSTEM and the manager's SID only; `logs\` and `models\` stay as they are.

#### What the director role gains

On a promoted machine no process facing the network runs as root or LocalSystem: the node listener
(23603) is `private-ai-manager`, the director's (23602) `private-ai-director`, the web service
`private-ai-bff`. The director's socket admits the manager's uid instead of uid 0 for promote, so the
socket's rule becomes "the bff and the manager" ("One binary, two roles", updated). A compromised node
manager acts on its instances and files (as any `configure` caller could) and can ask the helper its
three verbs; it cannot become root.

#### Slices (each leaves a working install, since every closed slice is deployed on this machine)

P1. **Linux helper, still root.** `pai-manager helper` with `Authenticate` and `SetBoot`, its socket and
    unit; the manager calls it. Done when: a peer other than `private-ai-manager` (and, while the manager
    is still root, uid 0) is refused before a frame is read; an id outside `valid_instance_id` is refused;
    `Authenticate` and boot on/off behave as today through a fake helper; the unit files are checked by
    `system_files.rs` tests.
P2. **Linux rights in place, still root.** The account (sysusers), the tmpfiles lines, the polkit rule,
    the owner annotation, the D-Bus policy for `private-ai-manager`. Done when: the files' tests pin each
    line; the rule's id pattern matches `valid_instance_id` in a test over the same cases.
P3. **Linux: drop root.** `User=` and the hardening in the unit. Done when: the unit test asserts the
    lines; after `xtask install` (the user's run, or the standing deploy) the services check (start,
    stop, save, boot on and off, sign-in) passes.
P4. **Windows helper, still LocalSystem.** `private-ai-helper` with `Ensure`, `Delete`, `SetBoot`. Done
    when: the spec it builds is pinned by tests from an id alone; an invalid id is refused; the
    DACL string grants the manager no change-config, `WRITE_DAC` or delete; type-checked.
P5. **Windows clients at identification level.** `PipeClient` opens with SQOS identification; the server
    refuses a higher level. Done when: tests pin the flags; type-checked.
P6. **Windows: drop LocalSystem.** The virtual account, the required privileges, the folders' ACLs in both
    MSIs. Done when: the MSI text checks pin them; the CI install, repair and uninstall pass.

**Where in the plan** (recommended): at the head of step 14, before its slice 1, since slice 1 creates
the node key as the manager's account; Linux (P1 to P3) then Windows (P4 to P6). The alternative, after
step 14's slice 4, would build the listener and the join on root and move them.

### Transport between machines

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. The manager protocol (u32 + JSON frames) over TLS 1.3, mutual, certificates from the director's CA** | rustls in the manager and the director; keys, CSRs and issuing with rcgen ( [docs.rs/rcgen](https://docs.rs/rcgen/latest/rcgen/)); `PipeClient` reused as is over rustls' `StreamOwned`, which is `Read + Write` ([docs.rs](https://docs.rs/rustls/latest/rustls/struct.StreamOwned.html)); `manager::pipe`'s dispatch reused on the node | A network listener in the manager (below); the join and renewal code is ours | **Recommended** |
| B. HTTPS + JSON (axum with TLS, mutual) | An HTTP mapping of every method, a second error shape | Same listener question, more code | No gain over A for a machine-to-machine call |
| C. gRPC (tonic, protobuf) | A schema, a code generator, a second protocol beside the pipe's | gRPC supports client certificates ([grpc.io auth guide](https://grpc.io/docs/guides/auth/)) | Worth it only for streaming (live logs to the web); later, if then |
| D. SSH with a forced command relaying frames to the local manager | No listener of ours; keys in `authorized_keys` with `restrict,command=` ([sshd(8)](https://man.openbsd.org/sshd#AUTHORIZED_KEYS_FILE_FORMAT)) | sshd required on every node: in the box only on Windows Server 2025, an optional feature on Windows 10/11 and Server 2019/2022 ([Microsoft Learn](https://learn.microsoft.com/en-us/windows-server/administration/openssh/openssh_install_firstuse)); enrolling writes another account's `authorized_keys`; the relay account becomes a new trusted caller | A good fallback if a network listener in the manager is refused |
| E. D-Bus over TCP | None | The specification: no integrity or confidentiality, non-local TCP deprecated ([D-Bus spec](https://dbus.freedesktop.org/doc/dbus-specification.html), "TCP Sockets", revision 0.33) | Rejected |

**Who listens.** The director dials the nodes; each node listens. Option A puts the listener in
the manager (unprivileged once "The node's manager without root or LocalSystem" is built, which comes first), the smallest design, since the manager already serves the protocol
and a node then needs only `-core` and the engine (a headless GPU box needs no bff). The alternatives
are a relay in the node's bff (which is sandboxed and unprivileged, but must then be installed on every
node and be trusted to grant `configure` on the director's behalf, the same power with more code)
or a new node agent (another account, unit, package and trusted caller). The risk is bounded so:

- **Off by default.** No port is open until a node's administrator enables it (`pai node enable`,
  `configure`); `pai node leave` closes it and forgets the peer.
- **Nothing is parsed before the handshake proves the peer.** rustls' client-certificate hook
  (`ClientCertVerifier`, [docs.rs](https://docs.rs/rustls/latest/rustls/server/danger/trait.ClientCertVerifier.html))
  accepts only a certificate chaining to the node's CA bundle with the name `director.pai.invalid` and
  the `clientAuth` EKU, valid now; a wrong peer is closed by TLS. The only exception is the join window (below): at most 15 minutes, the `Join` method alone,
  attempts limited.
- **TLS 1.3 only, ALPN `pai-manager/1`**: a client offering no matching protocol gets the fatal
  `no_application_protocol` alert ([RFC 7301](https://www.rfc-editor.org/rfc/rfc7301)), which also
  carries the protocol's major version.
- **Bounded**: a few connections at once, the existing 1 MiB frame, an idle timeout; the listener's
  threads never hold the manager's write lock while waiting on the network.
- Port: 23603, reserved in "Default TCP ports", set in the node's config, opened in the firewall by the
  administrator (the packages open nothing).

### Identity and joining: a private CA held by the director: accepted (user, 2026-11-21)

Revised 2026-11-21 (user, `PLAN.md` step 14): links between the nodes and the director are secured by
**a private CA the director holds**; this replaces the pinned self-signed fingerprints of 2026-11-15.
TLS 1.3 with mutual authentication gives confidentiality and integrity on the wire; **signatures** are
added only where proof is needed afterwards: the director's commands as recorded in a node's log, and
the model store's manifest.

**Crates** (all already the plan's, versions as read 2026-11-21): `rustls` 0.23 for TLS 1.3, ALPN, and
the verifiers (`WebPkiClientVerifier::builder(roots)`, which takes CRLs with `.with_crls`:
[docs.rs](https://docs.rs/rustls/latest/rustls/server/struct.WebPkiClientVerifier.html)), and
`export_keying_material` (RFC 5705 exporter, after the handshake:
[docs.rs](https://docs.rs/rustls/latest/rustls/struct.ConnectionCommon.html)); `rustls-webpki` under
it for chains, names and validity; `rcgen` 0.14 for keys, CSRs (`CertificateParams::serialize_request`)
and issuing (`CertificateSigningRequestParams::from_der`, feature `x509-parser`, then `signed_by` an
`Issuer`: [docs.rs](https://docs.rs/rcgen/latest/rcgen/struct.CertificateSigningRequestParams.html),
[CertificateParams](https://docs.rs/rcgen/latest/rcgen/struct.CertificateParams.html)). The CRL writer
is to be confirmed in rcgen at slice 5 (unverified); a serial set checked in a verifier wrapper is the
fallback.

**Names, not addresses.** Every certificate names a role under the reserved TLD `.invalid` (RFC 6761,
section 6.4), and the TLS client asks for that name whatever address it dials (rustls takes the
`ServerName` apart from the socket): `director.pai.invalid` for the director, `<node>.node.pai.invalid`
for a node, `<node>` being the registry name (letters, digits, `-`, at most 63). An address can change
with no new certificate; no public name or public CA is involved.

**Certificate profile** (user, 2026-11-21: ECDSA P-256; the CA 5 years, rotated at 4):

| Certificate | Key | SAN | Key usage / EKU | Lifetime |
| --- | --- | --- | --- | --- |
| CA | P-256, on the director only | none (subject `pai director CA <id>`) | `keyCertSign`, `cRLSign`; `is_ca`, path length 0 | 5 years, rotated at 4 |
| Director | P-256 | `director.pai.invalid` | `digitalSignature`; `serverAuth` (store and renewal listener) and `clientAuth` (dialing nodes) | 90 days, renewed locally from 30 days before expiry |
| Director signer | P-256, a key of its own (no TLS key signs records) | `signer.director.pai.invalid` | `digitalSignature`; one private EKU under the UUID arc `2.25.<uuid>` (ITU-T X.667), so no TLS verifier accepts it | 90 days, renewed locally from 30 days before expiry |
| Node | P-256, generated on the node, never leaves it | `<node>.node.pai.invalid` | `digitalSignature`; `serverAuth` (its listener) and `clientAuth` (renewal, store) | 90 days, renewed by the node from 30 days before expiry |

Every leaf is issued with `notBefore` one hour in the past (preference: absorbs small clock skew) and
the authority key identifier. A node trusts **only** the CA certificates of its trust bundle, and from
them only the name `director.pai.invalid` (as server, at the director's listener) or the same name as
client (at its own listener); the director trusts only its CA and, per node, the registry's name.

**No offline root** (user, 2026-11-21: "if the director is compromised there are no other problems left
anyway"): one CA, its key on the director only; no intermediate, no root kept elsewhere.

**Where the CA key lives** (user, 2026-11-21: a plain file). `/var/lib/private-ai-director/ca/ca.key`,
mode 0600, owner and group `private-ai-director` (the director's system user), in a directory of mode
0700 with the same owner, under the director's `StateDirectory=` (so systemd re-applies its owner and
mode at each start). No systemd credential and no TPM binding. Consequences, accepted: whoever can read
that file, root on the director's machine or any backup of its disk, holds the CA and so the fleet;
backups of the director's disk carry the key and must be kept like it. An optional manual export,
`pai-manager director ca export <file>` (run as the director's account, `sudo -u private-ai-director`, so
by an administrator of the director's machine: revised 2026-11-22, the key being readable by that account
alone), writes a copy encrypted with
a passphrase typed at the prompt, for an offline copy; restoring it on a new director keeps every node
joined. The process is unprivileged and hardened like the bff; a hardware key (PKCS#11) can come later.

**The join** (the director still dials, the code still comes from the node):

1. On the node, a `pai` member runs `pai node enable` (`configure`). The manager generates the node's
   P-256 key (`/etc/private-ai/node/`, 0600 `private-ai-manager`; Windows `%ProgramData%\private-ai\node\`,
   SYSTEM and the manager's service SID: "The node's manager without root or LocalSystem"), opens the listener in join mode with a **temporary self-signed certificate of that
   key**, and prints the **join code**: the key's SPKI SHA-256 (truncated to 128 bits) and a random
   128-bit secret, valid 15 minutes, single use.
2. In the director's web UI an administrator adds the node: its name, its address, the code.
3. The director connects, checks the node's temporary certificate against the code's SPKI hash before
   sending anything, and sends `Join{ca_bundle, director_name, mac}` with
   `mac = HMAC-SHA256(secret, ca_bundle || exporter)`, `exporter` being 32 bytes of
   `export_keying_material` with the label `pai-join`: the node learns the CA from the one party that
   knows the secret, on this very connection (a relay has another exporter value).
4. The node checks the MAC in constant time, then answers `Csr{csr, mac2}`, the CSR of **the same
   key** for `<name>.node.pai.invalid`, `mac2 = HMAC-SHA256(secret, csr || exporter)`.
5. The director checks `mac2`, that the CSR's public key is the one the code named, and that the CSR's
   name is the one being added, ignores every other requested extension (the profile above is the
   director's), signs, and sends `Certificate{chain}`. The node installs it with the CA bundle, leaves
   join mode, and from then on its listener verifies clients against the CA only.

**A joined node trusts only its cache, and fails closed** (user, 2026-11-21). Once joined, the node's
manager accepts on its network listener no connection whose client certificate does not chain to the
CA bundle in its local cache (`/etc/private-ai/node/`, beside its key) with the director's name, and
runs no forwarded command whose signature does not verify against that same cache. There is no
fallback: no plain listener, no trust on first use after the join, no other CA, no system store, and
the join window does not reopen by itself (only `pai node enable` by a local `pai` member, which starts
a new join). A missing or unreadable cache keeps the listener closed. Local clients (D-Bus, the named
pipe, the local bff) are unaffected: they keep today's OS identity, polkit and `pai` rules.

**Renewal, automatic and early** (user, 2026-11-21: 90-day certificates, renewal from 30 days before
expiry, every 5 minutes while connected, at once on reconnection). From 30 days before `notAfter` (day
60 of 90) the node's manager generates a new key and CSR and calls `Renew` on the director's listener
(port 23602, the store's; ALPN `pai-director/1`), authenticated by its current certificate. While the
director is **connected** (its listener answers the TLS handshake), a refused or failed renewal is
retried every 5 minutes, fixed, no backoff. While it is **disconnected** (the connection itself fails)
the node keeps a connection attempt every 5 minutes as its probe, and renews **at once** on
reconnection: the first successful connection to the director's listener, or the first authenticated
connection the director opens to the node's listener, whichever comes first. The new certificate
replaces the old one atomically (written, then renamed) and the old key is deleted. What the node says
as expiry nears: a failed renewal is a warning in its log (`node-cert-renewal-failed`, with the reason),
written when the reason changes and at most once an hour, so a 5-minute retry does not flood the log;
a daily `node-cert-expiring` warning from 30 days before `notAfter` (recommended over 7: a renewal
normally succeeds at its first attempt, so the warning only ever shows when something is wrong, and
then a month ahead); `pai node show` and the node's `GET /api/node` report the certificate's expiry and
the last renewal attempt, and the director's hub shows `certExpires` per node. The director refuses a node
on the deny list, a removed node, a CSR whose name is not the caller's, and an expired certificate.
Each reply carries the director's clock; a node whose clock differs by more than 5 minutes logs
`node-clock-skew` (operational requirement: NTP on every machine, since `rustls-webpki` judges validity
by the local clock).

**When a node's certificate expires** (the director unreachable for the whole renewal window, 30 days, or refusing it): the node runs
on (its instances, boot settings and local clients never depend on the director); the director's
handshakes to it fail and it reads `expired` in the hub; it cannot renew with an expired certificate.
It comes back by a new join (`pai node enable` prints a new code; the instances and files are kept);
there is no grace period (user, 2026-11-21).

**Revocation: refused renewal plus a deny list.** A refused renewal alone takes effect when the
current certificate expires, within 90 days at most; the deny list is what revokes at once. Removing a node puts its name and current serial on
the director's deny list, published as a CRL the CA signs and checked at **every** handshake the
director takes part in (as server: `WebPkiClientVerifier` `.with_crls`; as client: the same list
checked on the node's certificate), and refuses its renewals; an entry is pruned once the denied
certificate's `notAfter` has passed. Nodes keep no deny list: they trust one director name under one
CA, and a compromised director is a compromised CA (rotation below).

**Signed records.** Every command the director forwards carries `{node, principal, method, args
SHA-256, time, nonce}` signed by the signer key, with the signer's certificate; the node checks the
chain to its CA, the private EKU and the name, refuses a time outside 5 minutes of its clock or a nonce
seen in the last 10 minutes, and stores the signature with the log entry, so the log proves later
which director asked what for whom. The store's manifest is signed the same way.

**CA rotation.** Planned: the director creates the new CA and pushes the bundle {old, new} to every node
(`SetTrustBundle`, a signed command); once every reachable node has it, the director's own leaf and new
issuances move to the new CA; after 90 days every live node certificate is from the new CA and the
bundle {new} is pushed. A node that was unreachable meanwhile renews under the new CA if it still holds
the bundle, else joins again. A **compromised** CA key: every node joins again (`pai node leave`, a new
code), since the attacker could push bundles too.

A node has at most one director (one CA bundle, one director name): simpler rights, and a second
governor would be a question for the user. **Removal**: the deny list on the director, `pai node
leave` on the node (forgets the bundle and the certificate, closes the port). **A node reinstalled**
has a new key and no certificate: it joins again.

### Who may act on which node

| Option | Cost | Verdict |
| --- | --- | --- |
| **Delegation**: joining grants the director `control` and `configure` on the node; the director decides who among its users may act | Small: one new caller kind in the node's Authority | **Recommended now** |
| Per-node rights in the director (user or group to node list) | A rights model and its UI | Later, on top of delegation, without touching nodes |
| The same accounts on every machine (a directory: LDAP, AD), the node checking the named user's local `pai` membership | Needs a shared directory; the node trusts the director's word about who it is anyway | Only if the user's machines share one |
| A central identity provider (OIDC tokens verified by each node) | Token issuance, keys, expiry, an IdP to run | Later, if users come from outside |

How a web session maps to a node: the user signs in on the director machine's bff, checked by
**that machine's** manager (`Authenticate`, so that machine has `-core`); only a `pai` member gets a
session. The bff sends each call to the director with the session's principal
(`alice@<director name>`); the director admits only its bff, and the manager for promote (by peer credentials:
`SO_PEERCRED` on a Unix socket, [unix(7)](https://man7.org/linux/man-pages/man7/unix.7.html); "One binary,
two roles") and forwards the call to
the node with the same principal as a field. The node's manager authorizes the enrolled peer and logs
the principal with every change. No password leaves the machine it was typed for.

What each side can do if compromised: the bff, act as any administrator while compromised (as today on
one machine); the director, act on every joined node as an administrator until each node forgets
it; the network, nothing (mutual TLS); a node, nothing on the other nodes (it holds no credential to
them) and it cannot impersonate the director to other nodes.

### The bff and the web UI

- `bff.ini` `[Bff] Director = true` (default false) selects hub mode; explicit, so a director
  that is down shows as down instead of the UI quietly dropping back to the local machine.
- `GET /api/version` gains `"nodes": true|false`, so the web UI knows the mode without a probe.
- Hub mode adds `GET /api/nodes` (`[{name, address, state: reachable|unreachable|untrusted|expired|removed|incompatible, version, certExpires}]`),
  `POST /api/nodes` (name, address, code) and `DELETE /api/nodes/{node}`, and serves every
  instance and profile route under `/api/nodes/{node}/...`, same bodies and errors, plus the keys
  `director-unavailable` and `node-unavailable`. Local mode keeps today's routes; the web UI picks
  its base path from `nodes`. Everything is per node (instances, profiles, models), so the node is only a
  prefix.
- The web UI: a Nodes list on the Overview and node-scoped pages; the designer's brief first, as for
  every slice users see.
- Practical prerequisite: a hub is usually reached from another machine, so the bff's LAN access (TLS
  for browsers, `Secure` and `__Host-` on the cookie, which `PLAN.md` step 10 defers to this step) comes before
  the hub is useful beyond an SSH tunnel to its loopback.

### Failure modes

| Failure | What happens |
| --- | --- |
| A node down or unreachable | The director's per-node timeout (shorter than the bff's) answers `node-unavailable` for it; the others answer as usual (fan-out in parallel) |
| A write whose reply is lost | The node's write is atomic (rename); the UI says the outcome is unknown and reloads; the revision check (409) makes a retry safe |
| The director down | Nodes run on: systemd and the SCM own the instances and the boot settings, local `pai` and a local bff work; the hub's web UI shows `director-unavailable` |
| The director gone for good | Each node's administrator runs `pai node leave`; nothing else on the node changes |
| A node reinstalled, or its certificate expired or denied | Read as `untrusted`, `expired` or `removed`; it joins again |
| The director's CA key lost | Every node joins again, unless the optional manual export restores it |
| Version skew | Below |

### Packaging, upgrades and version skew

- **No package of its own** (revised 2026-11-22, "One binary, two roles"): `-core` ships
  `pai-manager` (both roles), the director's unit disabled and its sysusers entry
  (`private-ai-director`); a hub also needs `-bff`. Its own machine is a node, joined by the promote over
  `127.0.0.1`, one code path. Windows: later (the same service shape in the framework's MSI, installed
  manual and stopped, or not at all; a user question).
- **Nodes need nothing new**: the listener is part of `pai-manager` in `-core`, off until enabled.
- **Upgrades**: one package upgrades both roles at once on the director's machine, so its director and
  its own node never skew; the postinst restarts `private-ai-director.service` only when it was running
  (`deb-systemd-invoke` as for the other units), and never enables it.
- **Skew**: the ALPN name carries the protocol's major version (`pai-manager/1`); within a major,
  changes are additive (new methods, new optional fields), and a new `Version` method (no authorization)
  returns the node's framework version and protocol minor, so the director shows it and avoids
  methods an older node lacks (today an unknown method ends the connection with `BadRequest`,
  `manager::pipe`). The director supports the current and the previous major; upgrade it first.
  The join state lives in the node's config directory and survives package upgrades.

### The model store (R13, user 2026-11-21): accepted (user, 2026-11-21), the nodes pull

The user's words (2026-11-21, translated): "The director will host the models for all the nodes
and offer an endpoint to the hosts to download them locally."

- **What it is.** A folder of GGUF files the director keeps, each with a manifest entry
  `{name, size, sha256, origin}` (`origin`: the HF repo, commit and path it was taken from, or
  "uploaded"). For a file taken from Hugging Face the sha256 is checked at ingestion against the tree's
  `lfs.oid`, which `hf.rs` already reads; the manifest is the store's truth.
- **Who may download.** Only a joined node: a valid certificate from the director's CA, its name in
  the registry and not on the deny list.
  A node fetches only when told to by a `configure` call the director forwards for a signed-in
  administrator (`StoreFetch{name}`, its principal logged by the node like every change), or by its own
  `pai` member; nobody else, and never anonymously.
- **Channel and identity.**

  | Option | Cost | Risk | Verdict |
  | --- | --- | --- | --- |
  | **A. The node pulls: HTTPS `GET /store/<name>` on a director listener, TLS 1.3 mutual, certificates from the director's CA (the listener that also takes renewals)** | A listener in the director (unprivileged, its own port, 23602 as reserved in "Default TCP ports"); HTTP range requests give resume for free (RFC 9110, "Range Requests") | The director must be reachable from the nodes, the reverse of the answer to question 1 | **Recommended**: it is what the user asked ("an endpoint to download"), and a big transfer is a plain stream, not 1 MiB JSON frames |
  | B. The director pushes over the node's listener (`StoreWrite{name, offset, bytes}` frames) | No new listener | Base64 in 1 MiB JSON frames (a third larger), a long-held connection on the node's manager, resume by offset hand-made | Fallback if nodes cannot reach the director |

  The node's manager (its own account, `private-ai-manager` or `NT SERVICE\private-ai-manager`) does the
  transfer, since only it holds the node key (`/etc/private-ai/node/`, 0600 that account). It parses only TLS and HTTP headers; the body is hashed and
  written, never interpreted.
- **Integrity.** The node writes `<ModelsDir>/.store-staging/<sha256>.partial`, hashes while writing,
  and renames into `<ModelsDir>/models/store/<name>` (owned by the engine's account) only when size and
  sha256 match the manifest entry it read first over the same channel; a mismatch deletes the partial
  and refuses `store-hash-mismatch`. A name is held to the repo-path rule (`safe_repo_path`), so no
  manifest entry writes outside the staging and target folders.
- **Resume.** A failed or cancelled transfer keeps its partial; the next fetch sends `Range: bytes=<len>-`
  with `If-Range` on the sha256 as entity tag, so a changed file restarts from zero.
- **Storage and quotas.** The store lives in the director's state directory
  (`/var/lib/private-ai-director/store/`), capped by `[Store] MaxBytes` (refused `store-full`); a node
  checks its free space against the entry's size before it starts (`node-disk-full`). No per-node quota
  until a user asks for one.
- **Beside a node's own HF downloads.** Both stay: a profile with `hf-repo` still makes llama-server
  fetch from Hugging Face on the node, and the web UI's download (`POST /api/downloads`) still works. The store is a second source
  in the picker (`"source":"store"`, the same shape as `GET /api/hf/files`, Part 1 "Choosing the model
  file on the web"); once on disk a store file is a local file like any other, listed by
  `GET /api/node/model-files` and written as an absolute `model` path. A file already present with the
  same sha256 is not fetched again.

### Instance profiles across nodes (user, 2026-11-26; not built)

The director reuses the node's instance profiles ("Instance profiles", part 1) as the unit it deploys.
"Profile P on node N as instance X" means:
- copy `server@<s>.ini`, the model sections P lists, and P's section of `instance-profiles.ini`;
- pull the model files through the model store;
- then `CreateInstance(X, P)` on N, the port proposed by N's manager (P1: the address is the
  instance's, per node).

Ids are unique per node only (user, 2026-11-27): the director qualifies every id by node (`node/id`)
and never assumes one is global. Nothing of this is built before step 14.

**Desired state and reconciliation** (user, 2026-11-27; not built). The director pushes desired state:
the instance profile, its model sections and its server profile. Each node's manager applies it as
on one node ("Convergence", part 1): the intrinsic checks refuse a profile the director should
never have sent, the fit checks decide per instance, and each instance converges or keeps its last
good pair with a reason. The node reports `converged`, `reason` and `pendingRestart` per instance
through the same `ListInstances` fields. The director shows them per node and offers Restart. It
never restarts on its own. A node that missed a push converges at the next one, because the apply is
idempotent.

### Slices

Each test first; the coordinator may split further. Linux first; the Windows halves of 1 to 4 are
type-checked like the rest of the Windows code. P1 to P6 ("The node's manager without root or
LocalSystem") come before slice 1.

0. **The acting principal beside the transport caller**: built (Part 1, "Acting for a signed-in user":
   `Requester.principal`, the `<Method>As` methods).
1. **Node identity.** `pai node show|enable` creates the P-256 key and the temporary certificate and
   prints the code (after P1 to P6, "The node's manager without root or LocalSystem"). Done when: the key
   file is 0600 `private-ai-manager` (SYSTEM and the manager's service SID on Windows), the
   code's hash is the key's SPKI, a non-`configure` caller is refused.
2. **The listener.** TLS 1.3, ALPN, client certificates verified against the node's CA bundle with the
   name `director.pai.invalid` and `clientAuth`, `manager::pipe` dispatch with a new caller kind. Done
   when, over loopback with a test CA: a director certificate from it lists instances; a certificate
   from another CA, an expired one, one with another name or without `clientAuth` is closed before any
   frame; a wrong ALPN gets the alert; the bound on connections holds; with the cache missing or
   unreadable the listener stays closed, and local clients still work.
3. **The join.** Code, window, `Join` with its MAC over the exporter, the CSR bound to the code's key,
   issuing, install, `leave`. Done when: a right code leaves the node trusting the test CA and holding a
   90-day certificate for `<name>.node.pai.invalid` with `serverAuth` and `clientAuth`; a wrong, expired
   or reused code is refused and counted; a CSR of another key, or for another name, is refused; a MAC
   computed on another connection (a relay) is refused; requested extensions outside the profile are
   not issued; after the window only CA-issued clients pass; `leave` closes the port and forgets the
   bundle.
3b. **Renewal and the deny list.** `Renew` on the director's listener, the CRL at every handshake. Done
   when: a renewal from 30 days before expiry gives a new key and certificate; a removed node's renewal and handshake
   are refused; an expired certificate cannot renew; a skew over 5 minutes is logged; a denied entry is
   pruned after its `notAfter`; a refused renewal is retried every 5 minutes while the director
   answers; a node disconnected renews at once on reconnection (either direction); the failure warning
   is written at most once an hour; `node-cert-expiring` appears daily from 30 days before expiry.
4. **Delegated rights and the signed log.** Done when: the CA-authenticated director may `configure`
   (including the API key in reads); each change it makes is logged with its principal and the
   signer's signature; a command unsigned, signed by a certificate without the private EKU, outside
   the 5-minute window, or with a replayed nonce is refused.
5. **The director.** The role `pai-manager director` (module `manager::director`, no new crate), the CA
   (a plain 0600 file), its leaves and the signer, the registry, `add` against an in-process node. Done
   when: `parse_args` gives the director command for `director` and refuses an extra argument; the
   director started with effective uid 0 exits with an error before touching its state; the CA key is created as `ca.key` 0600
   `private-ai-director` in a 0700 directory; `ca export` writes a passphrase-encrypted copy that a
   fresh director imports and then still verifies the nodes' certificates; `add` with a code issues the node's certificate; a node presenting a
   certificate of another CA reads `untrusted`, an expired one `expired`; a stopped node reads
   `unreachable` within the timeout while another answers.
6. **Its local interface.** The protocol with `node` and principal on a Unix socket, the bff's uid and
   the manager's uid only. Done when: another uid is refused before a frame is parsed; calls reach the right node;
   `ListNodes` fans out.
7. **The bff's hub mode.** `Director`, `nodes` in `/api/version`, `/api/nodes`, the node-prefixed
   routes over a node seam. Done when: tests against a fake director pass and every local-mode
   test still passes unchanged.
7b. **Promote and demote.** `Promote` and `Demote` on the manager (`configure`), `pai node promote|demote`,
   over seams for systemd, the director's socket and `bff.ini`. Done when: a non-`configure` caller is
   refused; promote enables and starts the director unit, enrols the local node at `127.0.0.1:23603` (the
   fake director receives `AddNode` with the code the node's listener holds), writes `Director = true`
   and restarts the bff in that order; a promote failed at any step leaves the bff in local mode and a
   second run completes it; a node joined to another director is refused `node-has-director`; demote
   writes `Director = false` and restarts the bff before it stops and disables the director, and leaves
   the director's state directory in place.
8. **The web UI.** Designer's brief, then nodes on the Overview and node-scoped pages.
9. **Packaging.** In `-core`: the director's unit (`User=private-ai-director`, `StateDirectory=` 0700,
   `RuntimeDirectory=`, the hardening of the bff's unit) and its sysusers entry; checked by `xtask package`
   and its contents: the unit is in `-core`, not enabled by any preset or maintainer script, and restarted
   on upgrade only when active; installing is the user's run, then the end-to-end check on two machines
   (one promoted).
10. **The model store** (after 9). The manifest, ingestion from Hugging Face with the sha256 check, the
   pull listener, `StoreFetch` on the node with staging, hash and rename, range resume, `GET /api/store/files`.
   Done when, with a test CA over loopback: a node without a valid certificate is closed before any
   byte; a node with one fetches a file whose sha256 matches and it appears in `GET /api/node/model-files`; a corrupted body
   is refused `store-hash-mismatch` and leaves no file at the target; a cut transfer resumes from its
   partial; a full store refuses `store-full`; a manifest with a bad signature is refused.
11. **CA rotation** (after 10). Done when: with the bundle {old, new} pushed, nodes accept the
   director's leaf from either CA; renewals then come from the new CA; the bundle {new} leaves no node
   that renewed unable to connect, and a node still on the old CA alone reads `untrusted`.

What can wait: per-node rights, a central identity, nodes that dial out (NAT), a hardware CA key, gRPC streaming
for live logs, the director on Windows, promote and demote in the web UI, a CLI for the node list beyond
promote and demote, the gateway across nodes
(R11's routing across instances on several machines).

### What the current code should change before it hardens

- **The manager's caller model** (built: Part 1, "Acting for a signed-in user"). `Caller(String)` stays
  the transport identity and the user the bff vouches for is `Requester.principal`, carried by the
  `<Method>As` methods; the peer of slice 2 is one more kind of caller, not a third way to name a user.
- **The bff's identity.** `session::Identity { user }` (`can_configure` went with the 2026-11-15
  decision); let the user be a principal with its origin (the machine that checked the
  password), so a node's log can tell `alice@hub` from a local `alice`.
- **The bff's upstream.** Today one `ManagerClient` per request with fixed deadlines (`MANAGER_TIMEOUT`
  5 s for a read, longer ones for a write and a node read: `crates/bff/src/lib.rs`). Put the upstream
  behind a seam that returns a client for a node (one node, "local", in local mode), and budget timeouts
  per hop (node < director < bff < the web UI's).
- **The revision**: built where the text holds a secret (the server and model profile revisions are a
  SipHash-2-4 under a key drawn at each bff start, ddaa95fc: "Revisions that do not go stale on their
  own"); the instance profile entry's is an unkeyed SHA-256 (IP4c) of text that holds no secret.
- **A protocol version** (built: Part 1, "Acting for a signed-in user"): `Version` answers the
  framework version and the protocol (17 today, `manager::pipe::PROTOCOL`) to anybody; the clients
  have `version()` (`crates/core/src/client/pipe.rs`, `dbus.rs`) but nothing in production calls it yet.

### Questions only the user can answer

1. **Reachability.** Can the director always open a connection to each node (same LAN or VPN)?
   The design assumes yes; nodes that must dial out (behind NAT) need a different, larger transport.
2. **Rights.** Is "every administrator of the director (member of `pai` on its server) administers
   every joined node, after the node's own administrator approved the join" enough for now, or must
   rights differ per node from the start?
3. **The listener.** Is a network port opened by the manager itself (off until a node joins, mutual
   TLS before anything is read) acceptable, or must the manager never listen on the network (then SSH,
   option D, or a relay in the node's bff)?
4. **Platforms.** The director on Linux only at first, with Linux and Windows nodes?

Answers (user, 2026-11-15): 1. yes, the nodes are reachable (same LAN or VPN); 2. enough for now;
3. the manager's listener is acceptable; 4. Linux only at first, with Linux and Windows nodes.

The model store (2026-11-21), recommendation first: 5. **Direction**: the nodes pull from a listener on
the director (it must be reachable from them); or the director pushes over the node's
listener. 6. **Ingestion**: the store takes files from Hugging Face (sha256 checked against the tree)
and by upload; or Hugging Face only. 7. **Quota**: one cap on the store; or a cap per node as well.
Answers (user, 2026-11-21): 5. the nodes pull; 6. from Hugging Face (sha256 checked) and by upload;
7. one cap on the store, no per-node quota.

The private CA (2026-11-21), recommendation first: 8. **The CA key at rest**: an encrypted systemd
credential (host key, plus TPM2 when present) with a passphrase-encrypted offline export; or a plain
0600 file. 9. **A node whose certificate expired**: it joins again with a new code; or the director
renews an expired certificate within a grace period (for example 30 more days) when the node is not
denied, which weakens revocation by as much. 10. **Key type**: ECDSA P-256; or Ed25519. 11. **CA
lifetime**: 5 years, rotated at 4; or 10 years.
Answers (user, 2026-11-21): 8. a plain 0600 file (not the architect's recommendation), with the optional
manual export; 9. it joins again, no grace; 10. ECDSA P-256; 11. 5 years, rotated at 4.

One binary, two roles (2026-11-22), notes that block nothing, the default taken: 12. **Packaging**: the
director's unit and account in `-core`, disabled (default); or a small `-director` package so plain nodes
carry no director account. 13. **Demote and the CA**: demote keeps the director's state, so a promote
restores the fleet (default); or demote also deletes it, every node then joining again.

The node's manager without root or LocalSystem (2026-11-22), notes that block nothing, the default
taken: 14. **The remaining privileged part**: a helper with three fixed verbs per OS (default); or keep
those operations by hand (an administrator runs `systemctl enable` and the web UI loses instance
creation on Windows), with no privileged code at all. 15. **Windows helper**: always running and idle on
its pipe (default); or started on demand by the manager. 16. **Plan order**: at the head of step 14
(default); or as a step of its own before step 13's remaining work.

Open (architect, 2026-12-15): 17. **Upgrade of a released install** when the manager drops root: P2 and
P6 change the owner of folders that 2.99.1 to 2.99.5 created as root or LocalSystem. Recommended: the
tmpfiles `d` lines already adjust an existing directory's owner and mode on Linux (tmpfiles.d(5)), and
the files inside are replaced by rename; the MSI's folder ACLs apply on upgrade. To be confirmed in P2
and P6 by an upgrade test, not a fresh install.
