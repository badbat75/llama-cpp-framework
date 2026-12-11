# Architecture

The map of the framework's components, how they talk, who may do what, and what data each one owns;
then the design records. Kept by the `architect` agent (`.opencode/agents/architect.md`). It points to
the guides that hold the details rather than copying them: when this page and a guide disagree, the
guide and the code win, and this page is fixed.

Drawn views of this page: [docs/architecture/infrastructure.html](docs/architecture/infrastructure.html)
(deployment) and [docs/architecture/system.html](docs/architecture/system.html) (components and flows).

Part 1 is the baseline, what exists on 2026-11-15. Part 2 is the design of `PLAN.md` step 14 (R13, a
director), accepted by the user (2026-11-15, revised 2026-11-21 and 2026-11-22), not built.

## Part 1: the baseline

### Components

```text
  browser ──HTTP (plain)─────> pai-bff ─┐                     ┌─> llama.cpp@<id>  (Linux unit)
                                (fe/)   │  D-Bus + polkit     │   llama.cpp_<id>  (Windows service)
  pai (CLI) ────────────────────────────┴─────────────────> pai-manager ──systemd / SCM──┘
                                           named pipe + ACL   (root / LocalSystem)
                                                                  │ reads, writes
                                                                  v
                                                      the engine's instance files
```

| Component | What it is | Runs as | Guide |
| --- | --- | --- | --- |
| `pai-manager` (`crates/manager`) | The `private-ai-manager` service: lists, starts, stops the engine instances, reads and writes their files, runs every content check, decides who may do what. Keeps no state of its own: the service manager's state is the truth | root (Linux), LocalSystem (Windows); not on macOS | [crates/config/README.md](crates/README.md#through-the-manager-linux-windows) "Through the manager" |
| Engine instances | One OS service per instance id: `llama.cpp@<id>.service` (template unit shipped by the `llama.cpp` package), `llama.cpp_<id>` on Windows (created by the manager). Each runs `pai-manager run-instance <id>`, which reads `server@<id>.ini` and execs llama-server | `private-ai` (Linux, in `render`, `video`), `NT SERVICE\llama.cpp_<id>` (Windows) | `PLAN.md` step 1, [installer/AGENTS.md](installer/AGENTS.md) |
| `pai-bff` (`crates/bff`) + `fe/` | The web service: the API and the embedded React web UI. Plain HTTP on `bff.ini`'s `[Bff] Bind` and `Port` (all interfaces, localhost, or interfaces by name, one socket per address; an earlier `Listen` ip:port read while there is no `Bind`, converted at the manager's start: "Bind addresses as a choice", 2026-12-11), every request under a `Host` guard, sign-in checked by the manager | `private-ai-bff` (static system user, sandboxed), `NT SERVICE\private-ai-bff` | [crates/bff/README.md](crates/bff/README.md), `PLAN.md` step 10 |
| `pai` (`crates/cli`) | The command line: a client of the manager on Linux and Windows, spawns llama-server itself on macOS; `pai web` opens the web UI (the GUI `pai-config` was removed in 2.99.1: "Removing pai-config") | the user | [crates/README.md](crates/README.md) |
| `pai-core`, `pai-app` | Shared libraries: paths, INI, checks (`checks.rs`), the manager client (`client.rs`); the configurator's logic without a GUI | (linked) | [crates/README.md](crates/README.md) |

Packages (R12, `PLAN.md` step 11): the engine is its own package at its own version (`llama.cpp`
with the instance unit, the runtimes `llama.cpp-rocm|cuda|vulkan`; on Windows llama.cpp's own MSI,
which owns the instance services' lifecycle on repair and uninstall). The framework's
`private-ai-framework-core` (manager, its unit, D-Bus and polkit policies, sysusers), `-bff`, `-cli`,
`-config`; on Windows one framework MSI. macOS: split `.pkg`, no manager, no bff. Details:
[docs/build-packaging.md](docs/build-packaging.md), [installer/AGENTS.md](installer/AGENTS.md), the
Linux system files in `xtask/src/linux/system_files.rs`.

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
  the server in `crates/manager/src/manager/pipe.rs`). Methods: `ListInstances`, `Status`, `Start`,
  `Stop`, `Restart`, `ReadFile`, `WriteFile`, `BootEnabled`, `SetBootEnabled`, `Authenticate`, the
  `<Method>As` forms of the guarded ones (nine since slice 8: the seven of protocol 1, then
  `SetModelProfile` and `SetServerProfile`) and `Version` (protocol 1; "Acting for a signed-in
  user" below), plus `WriteFileIf` and `WriteFileIfAs`, the compare and swap of a write (protocol 2;
  "Saving the server file from the web" below). The protocol is 5 today (`manager::pipe::PROTOCOL`; 2.99.2 ships 4). The client works over any `Read + Write` stream.
- **The bff's HTTP API**: the routes and error shape `{key, args}` in
  [crates/bff/README.md](crates/bff/README.md); the contract the web UI is built against in
  `fe/briefs/api-contract.md`.
- **The instance files**: `server@<id>.ini`, `presets.ini`, `presets.ini.disabled` in the engine's
  configuration directory, written only by the manager; read by `run-instance` and by llama-server
  (`--models-preset`). Designed to become a pool per node with assignments to instances, each instance
  given a file the manager renders, `presets@<id>.ini` ("Nodes and instances" below).

### Identities and trust boundaries

| Identity | Holds | Trusted for |
| --- | --- | --- |
| The manager (root, LocalSystem) | Every right on the machine | Everything; the one authority over the instance files |
| `private-ai` / `NT SERVICE\llama.cpp_<id>` | Reads the instance files (group `private-ai`, mode 0640 for `server@<id>.ini`), its models and state | Running one engine; reaches no manager call that changes anything |
| `private-ai-bff` / `NT SERVICE\private-ai-bff` | No file but `bff.ini`; the manager's unauthenticated reads; no right of its own | Reads; asking the manager to check a password (`Authenticate`); naming the signed-in user on guarded calls (the `As` methods), the manager re-checking that user's `pai` membership at each call. The manager answers both only to this account ("Acting for a signed-in user") |
| A desktop user | Their own tree (`settings.ini`, `bench.db`) | `control` (start, stop, restart) in the active session without a password (Linux), as an interactive user (Windows) |
| An administrator | | `configure` (write a file, start at boot, read the API key) |
| A member of `pai-automation` (designed 2026-12-06, not built: "Unattended clients") | Nothing of its own | `control` and `tune` (model profiles: write, create, copy, delete the section; an instance profile's per-model entries: write, add, remove) with no password, from any session |

**Who is an administrator** (user, 2026-11-15, `PLAN.md` step 10 slice 6): a member of the group `pai`,
created empty by the packages, on every client. On Linux the shipped action `configure` defaults to
`no` and the rules file `50-private-ai.rules` answers `auth_self_keep` to a member of `pai`, `no` to
everyone else (`polkit_policy()`, `polkit_rules()` in `xtask/src/linux/system_files.rs`;
`subject.isInGroup`, [polkit(8)](https://polkit.pages.freedesktop.org/polkit/polkit.8.html)). On
Windows `configure` is a token in `pai` or the local system account, and an Administrators member
outside `pai` gets `control` only (`allowed` in `crates/manager/src/manager/windows.rs`). The web UI
is for administrators only: a sign-in succeeds only for a `pai` member.

Boundaries a call crosses: the browser to the bff (plain HTTP, a session cookie, on the address the
administrator set: the loopback by default, a LAN address and the wildcard served when chosen, with
every request under a `Host` guard that answers only this bff's names); the bff
and `pai` to the manager (the bus or the pipe, the caller identified by the OS, never by
anything it sends); the manager to systemd or the SCM; the instance to its files and GPUs. A browser
on another machine is the one way a request can come from outside this one, and it is chosen, not
default: the sign-in password and the cookie cross that wire in clear (no TLS in the bff, no
`Secure` on the cookie), which is what the administrator accepted when they chose it (2026-11-17).

### Data and where it lives

| Data | Owner | Where (Linux / Windows) |
| --- | --- | --- |
| Instance files | the manager | `/etc/llama.cpp/` / `%ProgramData%\llama.cpp\config\` |
| The bff's config | the administrator | `/etc/private-ai/bff.ini` / `%ProgramData%\private-ai\config\bff.ini` |
| Instance state (run, boot) | systemd, the SCM | the service manager |
| Instance logs | the instance | the journal / `%ProgramData%\llama.cpp\logs\` |
| Models, slot snapshots | the instance's account | `/var/lib/...` per the shipped defaults / `%ProgramData%\llama.cpp\models`, `state` |
| `settings.ini`, `bench.db` | the desktop user | `~/.config/private-ai/`, `~/.local/share/private-ai/` / `%LOCALAPPDATA%\private-ai\` |
| Web sessions | the bff, in memory | lost at restart, or ended by sign-out, idling out or the manager's first refusal of the user |
| The record of who acted | the manager | the journal of `private-ai-manager` (its stderr) / `%ProgramData%\private-ai\logs\private-ai-manager.log` |
| Web users' shared state (preferences, `bench.db`, tokens) | decided machine-wide, place not planned (`PLAN.md` step 10) | |

The exact paths and modes are in `AGENTS.md` "Key conventions" and "Through the manager".

### Where the web sign-in stands (2026-11-16)

Shipped: `Authenticate(user, password) -> (ok, can_configure)` in the manager, answered only to the
bff's account (`Authority::is_bff`: the bus name's uid on Linux, the service SID on Windows), the
password checked through PAM service `private-ai` (`crates/manager/src/manager/accounts.rs`) or
`LogonUser` (`windows/logon.rs`), `can_configure` from membership of `pai` (`PasswordChecker::is_member`
in `service.rs`); the packaging (part 2b) and the bff's call (part 2c, de07ddf: `SystemAuthenticator`,
every session a `pai` member, `session::Identity { user }`); and, below, every route behind a session
calling the manager for the session's user, so `GET /api/instances/{id}/server` answers a member.

### Sign-in hardening (SI, PLAN.md step 10 item 6's leftovers): built 2026-12-03 (SI2, SI4 12c0dd75; SI1 d51935f2; SI3 after them)

Not seen running: SI2's PAM read in a real sign-in, SI3's call site and SI4 on Windows. The table's "At HEAD" is the
code before the slices.

The boundary: anyone who can reach an address the bff listens on (`[Bff] Bind`, the LAN on this node) may `POST /api/session`; the bff is
the only account `Authenticate` answers; the manager checks the password as root or LocalSystem. Checked in
the code on 2026-12-03 (`crates/bff/src/session.rs`, `manager/accounts.rs`, `windows/logon.rs`,
`action_log.rs`). No protocol change and no user decision in any slice.

| Leftover | At HEAD | Ruling |
|---|---|---|
| Abandoned or timed-out check keeps its thread | Real: the slot is given back while the `spawn_blocking` thread runs on (tokio: such a task cannot be aborted), and the D-Bus and pipe calls have no bound of their own | SI1 |
| No cap across user names | Real: the only key is (lowercased name, address) | SI1 |
| `PAM_USER` not read back | Real: membership is looked up, and the session named, by the typed name | SI2 |
| `PAM_MAXTRIES` an error | Real: 503, recorded nowhere | SI2 |
| `.\user`, `HOST\user` | Real on Windows only: each has its own counters, and `.\user` may pass `LogonUserW` and not be found by `NetUserGetLocalGroups` (403) | SI3 |
| `private-ai-manager.log` uncapped | Real on Windows, and any local user's refused call appends to it | SI4 |
| UPN spelling | Real, but fails closed at membership: the API documents only `User` and `DOMAIN\User` | Excluded |
| `PAM_RHOST` | Real, unset | Excluded |
| Password not zeroed | Real | Excluded |

**SI1, the bound and the address cap (bff, every OS).**
- A `tokio::sync::Semaphore` of 8 permits, in `Sessions`. The owned permit moves INTO the blocking closure, so
  it is released when the check ends, not when the request does. Waiting, not refusing at once, because a
  wrong password holds its thread for PAM's failure delay.
- **The check belongs to a task, not to the request** (amended 2026-12-03 after the review: an aborted guess
  used to free its slots uncounted, and a later probe's delay told whether it was right). After the
  reservation, a `tokio::spawn`ed task owns the pair and address slots, waits for a permit, runs the check,
  records a 401 or 403, frees the slots and only then sends the outcome to the handler. An aborted request
  changes none of it. The handler waits `sign_in_timeout` from the reservation, then answers 503
  `session-unavailable`.
  - No permit by that deadline: the task ends, the check never starts, the slots are freed uncounted (nothing
    was asked, so nothing is learned).
  - A STARTED check holds its slots to its end and its answer counts, whether or not anyone still waits.
    Freeing it at the bound would be an oracle: queued so that it starts just before the deadline, a right
    password answers in time and a wrong one is an uncounted 503. This replaces "frees its place at the
    bound, the next request is checked". `Unavailable` or a panic frees uncounted.
  - The handler, not the task, inserts the session and clears the pair on a success. Aborted or late: no
    session, nothing cleared, nothing counted.
  - A hung PAM or manager keeps its slots (429 for that pair at 5, that address at 10) and its permits (503
    for everyone at 8) until the manager restarts: the calls then break, answer `Unavailable` and free all. No
    other thread starts meanwhile. Fails closed; accepted, since sign-in cannot work then anyway.
- Per address, over every user name: at most 10 in `WINDOW` (60 s) of 401s, 403s and checks in flight
  together; the next is 429 `session-too-many-attempts` with the seconds until the oldest leaves (`WINDOW`
  when only pending ones fill it), checked before a pair entry is created, so it also bounds the map. A
  success clears the pair as today and never the address (a valid account would reset a spray). A 429 and a
  503 whose check never started add nothing. The pair rule is otherwise unchanged.
- Accepted, no per-address share of the permits: they are FIFO and an address gets 10 wrong checks a minute. At
  PAM's 1 to 3 s each (pam_unix asks for about 2 s on a failure, `pam_fail_delay(3)` varies it by up to
  half) 8 permits serve 160 to 480 checks a minute, so keeping them all busy takes at least 16 addresses, one
  burst of 10 delays the others by about one check, and a burst from two by about two. A share of 4 would
  only move that number. An administrator's own right passwords are not counted; they may do worse by design.
- Accepted: a proxy or NAT shares one count, and its signed-in sessions are not affected; an attacker with many
  addresses (IPv6 included) is held by the 8 permits and the OS's own lockout only.
- Tests (`tests/session.rs`): 8 blocked checks, then a ninth is 503 and the authenticator saw 8 calls, and a
  check released lets the next through; the same after the requests were dropped; 5 dropped wrong checks,
  once ended, lock the pair, and held meanwhile they already make its next request 429; the same for 10
  names and the address, and for dropped 403s; a check that outlives the bound answers 503, keeps its slot
  (the old test that the next request is checked changes), and counts when it ends wrong; a request whose
  wait for a permit times out never reaches the authenticator, even after a permit frees, and is not
  counted; a dropped or late success leaves no session (the store's count, a unit test) and clears no failure; 10 names wrong from one
  address, the eleventh 429 with nothing asked, another address still checked; a success between does not
  reset it; 403s count; the window passing reopens it. Tests that fail more than 10 times from the one
  `CLIENT` address need a second address.

**SI2, PAM's verdict (manager, Linux).** After `pam_authenticate` and `pam_acct_mgmt` succeed and before
`pam_end`, `pam_get_item(PAM_USER)` (item 2) is read: anything but the typed name byte for byte, null or a
failed read included, is `Ok(false)`. "That is, following authentication, PAM_USER identifies the local entity that
gets to use the service", and a module may map it. Refused rather than adopted: adopting it needs the
canonical name in the reply, and no stack shipped here maps it. `PAM_MAXTRIES` (11) joins the refusals.
A refused mapped name reads as a wrong password; the user types the canonical one.
Pure function `verdict(status, step, text, typed, pam_user) -> Result<bool, PasswordError>`, tests: equal, case
folded, other name, null, MAXTRIES, an unknown status still the error. The FFI call itself: a real sign-in
after the deploy (the user's), since no test calls PAM.

**SI3, one name per local account (bff, Windows).** `account_name(typed, computer)`: `.\x` and `<computer>\x`
(ASCII case aside) become `x`, only when `x` is not empty and holds neither a backslash (else `.\.\x` would fold to
`.\x`, a second spelling the manager accepts) nor an `@` (the manager reads a bare `a@b` as a UPN, so the
fold would change which account is checked); everything else is unchanged. `computer` is `COMPUTERNAME`; unset, only `.\` is
folded. The result is what keys the pair, is sent to `Authenticate` and names the `Identity`, so the manager's
`As` lookups get a spelling the API documents. Applied under `cfg(windows)` only (`\` is an ordinary
character elsewhere). A spelling not folded (UPN, an unusual case) gets its own pair counters but shares
SI1's address cap, so the cap, not the folding, is the guarantee. Tests: the pure function, on Linux; the call site
is type-checked.

**SI4, the log's cap (manager, used on Windows).** `FileActionLog::record`, under its lock: when the file is
10 MiB or more, it is renamed to `private-ai-manager.previous.log` (replacing it) before the append; a
rename that fails (a reader holds it) appends as today and is tried again at the next record. A record is never
dropped for the cap. So the cap is best effort: Users may read the log, and one who keeps it open without
delete sharing (`FILE_SHARE_DELETE`) blocks the rename and the file grows while they do (accepted). Accepted: a flood of refused calls can rotate older records away (20 MiB kept).
Tests on Linux with a small cap passed in: under, at, two rotations keep one previous, a failed rename (the
previous name a non-empty directory) still appends. Windows type-checked. Then the docs agent corrects
"no size cap" in `installer/AGENTS.md` and `installer/TEST-PLAN.md`.

Order: SI1, SI2, SI4, SI3; independent.

**Excluded.**
- `PAM_RHOST`: needs `Authenticate(sss)` on both transports (strict D-Bus signature; a pipe field an older
  manager ignores) to improve one log field; no module in the shipped stack decides on it. Reopen if a node's stack
  uses `pam_access` by host or the address is wanted in the auth log.
- Zeroing: Microsoft asks for `SecureZeroMemory` after `LogonUserW`, but the same password stays in the HTTP
  body, the JSON value, the D-Bus or pipe message and the bus daemon, which neither program can clear; wiping
  the last copy alone buys nothing measurable, and who reads either process's memory is root or the bff, which
  sees the next password anyway. Reopen when the transport can be wiped whole.
- UPN resolution: directory lookups for a case already refused. A domain member uses `DOMAIN\user`.
- `Secure` and `__Host-` on the cookie: only with HTTPS, not served; plain HTTP on the LAN stays the larger
  exposure (the password crosses in clear, accepted by the user 2026-11-17).
- "Access this computer from the network" denied by a hardened baseline: the administrator's policy, refused
  closed (`ERROR_LOGON_TYPE_NOT_GRANTED`).

Sources: Linux-PAM `_pam_types.h` (the numbers) and `pam_get_item(3)` (PAM_USER); Microsoft `LogonUserW`,
`NetUserGetLocalGroups`; tokio `spawn_blocking`. The limits 8, 10 and 10 MiB are choices, not measured.

### Acting for a signed-in user (step 14 slice 0 and step 10 slice 6b part 3)

Designed 2026-11-15, **built** 2026-11-16 (adab61c the core, 1d2e12c the pipe, b2f3777 D-Bus, c03d911
and 4216745 the log, then the bff's connect), reviewed against this text by the architect; the
Windows side is type-checked only. One design serves both: the bff names the signed-in user on each
guarded call, and the director will later name its user the same way (Part 2, slice 4).

**The model.** The manager's core stops taking a bare `Caller` for a guarded call and takes a
`Requester { caller: Caller, principal: Option<Principal> }` (`service.rs`), `Principal(String)` a user
name some trusted caller vouches for. `Caller` stays the transport's identity (bus name, token SID);
the principal is never folded into it, and a later enrolled peer is one more kind of caller, not a
third way to name a user.

**How it travels.** A principal is carried only by new methods whose name says so, the same names on
both transports:

| D-Bus (`org.privateai.Manager1`) | Pipe request | Reply |
| --- | --- | --- |
| `StartAs(s principal, s id)`, `StopAs`, `RestartAs` (same) | `{"method":"StartAs","principal":"alice","id":"default"}` | as `Start` |
| `ReadFileAs(s principal, s name) -> (b exists, s text, b withheld)` | `{"method":"ReadFileAs","principal":..,"name":..}` | as `ReadFile` |
| `WriteFileAs(s principal, s name, s contents, b keep_api_key)` | `{"method":"WriteFileAs","principal":..,"name":..,"contents":..,"keep_api_key":..}` | as `WriteFile` |
| `WriteFileIfAs(s principal, s name, s contents, s expected)` | `{"method":"WriteFileIfAs","principal":..,"name":..,"contents":..,"expected":..}` | as `WriteFileIf`: `Changed` when the file's bytes are not `expected` |
| `SetBootEnabledAs(s principal, s id, b enabled)` | `{"method":"SetBootEnabledAs","principal":..,"id":..,"enabled":..}` | as `SetBootEnabled` |
| `Version() -> (s version, u protocol)` | `{"method":"Version"}` | `{"ok":{"version":"<framework>","protocol":5}}` |

`ListInstances`, `Status`, `BootEnabled` and `Authenticate` get no `As` form: they need no right, or
answer the bff alone. On the pipe a `principal` field on any other method is `BadRequest`, and an `As`
method without one is `BadRequest` too (a manager older than protocol 1 ignores unknown fields, which is
why the principal travels in the method's name).

| Option for the principal | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. New `<Method>As` methods, same names on both transports** | Six one-line methods per face; the existing methods and every desktop client untouched | None found: an old manager answers `UnknownMethod` (D-Bus) or `BadRequest` (pipe), so the principal can never be dropped | **Chosen** |
| B. An extra argument on the existing methods | Every client changes at once; an empty string as "no principal" is a sentinel | A mixed install fails every call | Rejected |
| C. An `a{sv}` options dict (D-Bus), an optional field (pipe) | One generic shape | An older pipe server ignores the unknown field and runs the call as the bff: safe today only because the bff has no right, silent escalation the day it gets one | Rejected |
| D. A ticket the manager issues at `Authenticate`, sent instead of a name | Session state in a manager that keeps none; lost at its restart | A compromised bff could act only for users who sign in while it is compromised, but it captures their passwords then anyway | Not now |

**Who may send a principal.** Only the bff's account, as for `Authenticate` (`Authority::is_bff`: the
uid behind the bus name, `GetConnectionUnixUser`, against `private-ai-bff`'s, both looked up per
call; on Windows the connection token's SID against the bff's service SID). Anyone else sending an
`As` method is refused `NotAuthorized` before anything else is asked, logged, and nothing is done:
refused, never downgraded to a call as the sender.

**What the manager checks for a principal**, in this order, each failure `NotAuthorized` with
nothing done and the later checks not asked:

1. the caller is the bff (above);
2. the name is well formed: 1 to 256 bytes (the bff's own `MAX_USER_BYTES`), no control character
   (so no NUL, no newline in a log line);
3. the principal is a member of `pai` **now**: `PasswordChecker::is_member(principal)`, the same
   lookup `Authenticate` uses, at every call, never cached by the manager, never taken from the bff.
   Linux: `getgrouplist(3)` over NSS (`accounts::group_names`); Windows: `NetUserGetLocalGroups` with
   `LG_INCLUDE_INDIRECT` (`windows/logon.rs`). A failed lookup or an unknown account is false.

Both `control` and `configure` need membership (the web UI is for administrators only, user
2026-11-15), so the action does not change the answer; a principal's `ReadFileAs` of an instance file
is never withheld (`withheld: false`). polkit is never asked for a principal: its subjects are a
process, a session or a bus name
([polkit Authority interface](https://www.freedesktop.org/software/polkit/docs/latest/eggdbus-interface-org.freedesktop.PolicyKit1.Authority.html),
"Subject"), and the only one at hand is the bff's, so asking would authorize the bff, not the user.
The password polkit's `auth_self_keep` would ask was checked by the manager at sign-in; the session
(30 minutes idle) stands in for polkit's keep.

**A principal call does not need the bff's own rights**, and the bff keeps none: the right is the
pair (the bff's account, a current `pai` member). Requiring both would mean granting the bff
`control`/`configure` on its own, which a call without a principal could then use.

**Fail closed.** A user removed from `pai` is refused at their next call, and the bff ends that
session at the first refusal: the route answers 403 `session-not-administrator` (the sign-in's key for
the same fact, 5f0d405) and the same cookie is then 401 `session-required` (user, 2026-11-16, reversing
this design's earlier "the session lives on").
Only the manager's `NotAuthorized` ends it; an unavailable or slow manager, an unknown instance or any
other failure keeps the session, being the bff's news and not a refusal of the user. A deleted account
fails the lookup. A site caching NSS (`nscd`, `sssd`) delays
a removal by that cache's lifetime (nscd.conf(5), sssd.conf(5)): the manager adds no cache of its own.
An old manager refuses every `As` method (the bff answers 502 `client-other`); the Linux packages pin
`-bff` to `-core` at the same version and Windows ships one framework MSI, so that skew needs a
broken install.

**Version.** `Version` needs no right; `version` is the manager's framework version, `protocol` an
integer that grows with each additive change (1 = the `As` methods and `Version`; 2 = `WriteFileIf`
and `WriteFileIfAs`; the TLS major of
Part 2 rides in ALPN). The client side is an inherent method on `DbusClient` and `PipeClient`, not on
`ManagerClient`: `version() -> Result<Option<ManagerVersion>, ClientError>`, `None` for a manager
older than the method (D-Bus `org.freedesktop.DBus.Error.UnknownMethod`; pipe `BadRequest`, after which
the server has closed the stream and that client is spent: open a new one). Nothing calls it in
production until the director; the bff does not (same-version packages).

**The log of who acted.** Every guarded call, done or refused, writes one record through a seam
(`Manager::with_log`, an `ActionLog` trait, a fake in tests): `action`, `target` (id or file name),
`caller`, `principal` (`-` when none), `outcome` (`ok`, `refused`, or the error name). Values are
written with Rust's `{:?}` quoting, so nothing in a name can forge a record; never a password or file
contents. A sink never fails a call: a record it cannot write is lost, the action stands
(`crates/manager/src/manager/action_log.rs`). Linux: one line on stderr (`WriterLog`), which the unit
sends to the journal. Windows: one append write per record to
`%ProgramData%\private-ai\logs\private-ai-manager.log` (`FileActionLog`, `manager_log_path`), the
service having no console; the manager creates `logs\` at its first record, which inherits the
protected DACL the framework's MSI puts on `%ProgramData%\private-ai` (SYSTEM and Administrators full,
Users read: `MachineDataRoot` in `installer/private-ai-framework.wxs`), so any local user reads the
records and only SYSTEM and Administrators write them; a user cannot pre-create `logs\` to redirect
the manager's writes. The MSI does not know the folder, so the file outlives an uninstall. **No size
cap or rotation yet**: it grows with every guarded call. A record, read by administrators and scripts,
so a literal format, not a strings-file text (as the comments written into `server.ini`).

**The client and the bff.** `ManagerClient` is unchanged; `DbusClient` and `PipeClient` gain
`acting_for(user)`, a client bound to a principal whose guarded methods send the `As` forms (its
unguarded ones are unchanged), so `pai-config`, `pai` and `pai-app` change nothing. The bff's `Connect`
becomes `Fn(Option<&str>) -> Result<Client, ClientError>`: `system_connect(Some(user))` returns the
bound client. The rule for routes: **every route behind a session connects as the session's user**
(`Sessions::current`, never a name from the request), so a removed member is refused at once;
the session-gated reads that need no right of the user (`/api/version`, `/api/instances`, GET boot: 401
`session-required` with no session, checked with `Sessions::peek`, which moves no idle deadline; a600a46,
user 2026-11-19) and the authenticator connect with `None`, as the bff.
Built: `Connect` and `system_connect` in `crates/bff/src/lib.rs`, the server read in
`crates/bff/src/server.rs` (the only route behind a session today), `Sessions::end` in
`crates/bff/src/session.rs`, shared with sign-out. A route added behind a session follows the same
two rules: connect with the session's user, end the session on `NotAuthorized`.

**Trust boundaries crossed.** Browser to bff: the session cookie. Bff to manager: the kernel's peer
identity (bus uid, pipe token) authenticates the bff; the bff vouches for the principal; the manager
re-checks the principal's group itself. What each side can do if compromised: the bff, act as any
current `pai` member by naming them (accepted by the user, 2026-11-15: "the bff vouches"), never as
anyone else and never beyond `control`/`configure`; a local user who is not the bff, nothing new (every
`As` call refused and logged); a `pai` member, what they can already do from the desktop.

**Slices**, each test first, in order (all five built; kept as the record of what each pins):

1. **The core (step 14 slice 0).** `Requester`, `Principal`, the three checks, `read_file` unwithheld
   for a principal. Done when unit tests in `service.rs` with `FakeAuthority` and `FakePasswords` pin:
   the bff with member `alice` starts an instance, `is_member("alice")` asked, `is_authorized` (polkit)
   never; a non-bff caller with a principal is refused, `is_member` not asked, the service not called;
   the bff with a non-member is refused; a member removed between two calls is refused on the second;
   an empty, NUL-, newline-bearing or 257-byte name is refused with nothing asked; calls without a
   principal ask `is_authorized` as today (the existing tests unchanged).
2. **The pipe and `Version`.** `pipe.rs` parses the `As` methods and `Version`; `PipeClient::acting_for`
   and `version`. Done when: `acting_for("alice").start("default")` sends exactly
   `{"method":"StartAs","principal":"alice","id":"default"}` and the server reaches the core with that
   `Requester`; `principal` on plain `Start`, and `StartAs` without it, are `BadRequest`; `Version`
   answers `CARGO_PKG_VERSION` and 1; `version()` against a server answering `BadRequest` is `Ok(None)`.
3. **The D-Bus face.** The same methods on `ManagerInterface`, `DbusClient::acting_for` and `version`.
   Done when, over the peer connection of `manager_dbus_e2e`: a bound client's `StartAs` from the
   caller `FakeAuthority` marks as the bff starts the instance; from another caller it is
   `NotAuthorized` with nothing started; `Version` answers; `version()` against an object without it is
   `Ok(None)`.
4. **The log.** `ActionLog`, the Linux stderr writer, the Windows file writer (type-checked only).
   Done when a fake log holds one record per guarded call with caller, principal and outcome, refusals
   included, and a name with a quote or newline cannot produce a second record.
5. **The bff (step 10 slice 6b part 3).** `Connect` takes the principal. Done when: `GET
   /api/instances/{id}/server` with alice's session connects with `Some("alice")` and answers 200;
   without a session it answers 401 and never connects; `/api/instances` and the authenticator connect
   with `None`; the manager's `NotAuthorized` still maps to 403 `client-not-authorized` and ends that
   session alone, every other failure keeping it.

Then the docs agent updates `crates/bff/README.md`, "Through the manager" and the pipe client's header.

**As built** (eff112d closed the slice, the earlier parts ddaa95f, 11fabbf, c092d0e, 86dbcb3): as
designed, with one correction found in review, and one key that moved later (5f0d405). Slice 5's
`NotAuthorized` answer is recorded above as 403 `client-not-authorized`; today a signed-in route answers
403 `session-not-administrator`, the sign-in's key for the same fact (`control.rs` `action_failure`,
`server.rs`, `presets.rs`), and `client-not-authorized` is the 502 of a read that connects as the bff, the
instances list and the boot read (behind a session since a600a46) (`control.rs` `read_failure`, `lib.rs`). The 503/504 line above words a timeout
as 504; the
built rule turns on one fact, settled by one atomic shared by the handler and its blocking task: while
the write was never asked a time limit or a dead stream is 503 `client-unavailable` (the task then
never writes, the file is what it was), from the moment the write was sent it is 504
`client-timeout` (the outcome unknown). `crates/bff/README.md` and `crates/README.md` "Through
the manager" carry the built shapes; `fe/briefs/api-contract.md` keeps two lines the code settled: the
checks named there are `pai-core` `server_cfg::check`, and a done write with a failed status read is
a 200 `running: true`.
Later, not needed now: the manager returning the canonical account name at `Authenticate` (PAM may
fold case: a mismatch is refused by SI2). The Windows log file's cap is SI4.

### Slot snapshots at a stop (step 10 slice 9b)

Designed 2026-11-16, accepted by the user the same day (before the MVP's run; the 5-minute budget
below; the restore at start as slice 9d); built the same day (commits 05a315f to 17a66a0, "As built"
below). Requirement: with `SaveStateOnShutdown` on, a stop or restart saves the
slot snapshots first, whoever asks (the web UI, `pai`, `systemctl`, the SCM, a reboot).

**Before 9b** (read in the code): only the client saved. `pai-app` `slot_state::save_all` asks the router's
`GET /models` on `127.0.0.1:<Port>` for the loaded models and posts `/slots/0?action=save` per model
(the router proxies it; llama-server itself writes the file into its `--slot-save-path`), then prunes
the other dumps; the GUI (`gui.rs`, stop worker) and `pai server stop` (`cli.rs`
`snapshot_before_stop`) call it before asking the backend to stop. The manager and the bff do not
link `pai-app`. Under the manager, any other stop saves nothing: the Linux unit `llama.cpp@.service`
execs llama-server (`manager.rs` `run`, `cmd.exec()`) and has no `ExecStop=`; the Windows
`instance_main` (`windows/entry.rs`) kills the child on `Stop`, accepts neither preshutdown nor
shutdown. The restore runs only in the client after its own start (`restore_newest`), and on Linux it
lists `paths::instance_state_dir()`, under `/var/lib/private-ai` (mode 0750, `StateDirectoryMode` in
`instance_unit()`), which a desktop user outside the group `private-ai` cannot read: by the code the
restore under the Linux manager finds nothing (not run, `read_dir` failing reads as no dump).

**Options.**

| | (a) the manager saves in `Stop`/`Restart` | (b) the instance saves at its own stop | (c) the clients keep saving (bff gets a copy) |
| --- | --- | --- | --- |
| Stops covered | only those through the manager; not `systemctl`, the SCM, a reboot | every stop of the service, reboot included | only the clients' own |
| Who calls llama-server | root / LocalSystem over loopback; prunes, as root, a folder the service user owns | the service's own account, its own server | each client |
| Which port and folder | `server@<id>.ini` now, which may differ from what runs (a saved, not yet applied port: the usual "save, then restart") | the launched argv: exactly what runs | as (a) |
| Request timeouts | the manager call blocks for the save: the bff, `pai`, the GUI each need a limit above an unmeasured save | the stop is a job; the call returns once accepted, the existing 5 s fit | the bff's call blocks for the save |
| Protocol change | none, but the manager links the HTTP client | none | none |

**Recommendation: (b).** It is the only option that covers reboot and `systemctl stop`, it takes the
port and folder from what is running rather than from a file that may be ahead of it, it adds no
privilege (the save already writes as the service account, since llama-server writes the file), and it
keeps every manager call a short job submission.

**The design.**

1. **One save leg in `pai-core`.** `slot_state::save_all` moves from `pai-app` to `pai-core` with the
   loopback HTTP client it needs (`pai-app` `http.rs`; `bench::exec` keeps using it from there or the
   core, the coder's choice), taking `(port, dir, budget)` instead of a config; `pai-app` keeps a thin
   wrapper so macOS behaves as now. Two changes: a **budget**, a deadline for the whole save (each
   request's read timeout is the time left), so no save outlives it; and **save then rename**: the
   save asks for `<stem>.llamastate-partial` and renames it to `<stem>.llamastate` on success, so a
   save cut short never destroys the previous dump (the partial name passes llama.cpp's
   `fs_validate_filename`: no `..`, no trailing dot, `common/common.cpp` v1.0.0; its extension is not
   `llamastate`, so the restore never picks it). A pure `slot_target(args) -> Option<(port, dir)>`
   reads llama-server's argv: no `--slot-save-path` is `None` (the feature was off at launch, whatever
   the file says now), no `--port` is `server_cfg::DEFAULT_PORT`.
2. **Linux: `ExecStop=`.** The unit gains `ExecStop=pai-manager save-slots %i` and `TimeoutStopSec=`.
   The new subcommand reads `$MAINPID` (unset when systemd knows the main process already exited, so a
   crash saves nothing and returns at once), takes `/proc/<pid>/cmdline` through `slot_target`, saves
   within the budget, logs one line per model to the journal, and always exits 0. systemd runs
   `ExecStop=` only after a successful start, also when the process ended on its own, as the unit's
   `User=`, and bounds each command by `TimeoutStopSec=`, after which it skips to SIGTERM and later
   SIGKILL ([systemd.service(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html),
   `ExecStop=`, `TimeoutStopSec=`, the `+` prefix). `RestartUnit` and shutdown go through the same stop.
3. **Windows: `run-instance` saves.** On `Stop`, and on `Preshutdown` (newly accepted), `instance_main`
   reports `StopPending`, saves on a worker thread with the target taken from the `Command` it
   spawned (`get_args`), raises `dwCheckPoint` within each `dwWaitHint` while it waits
   ([SERVICE_STATUS](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_status):
   a hint passing without a new checkpoint lets the SCM or the controller assume a failure), then
   kills the child as today. The control handler only signals, as now (the SCM wants it back within
   30 s, [HandlerEx](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nc-winsvc-lphandler_function_ex)).
   The manager sets each instance service's preshutdown timeout (`ChangeServiceConfig2`,
   `SERVICE_CONFIG_PRESHUTDOWN_INFO`) at creation and in its sync: the default is 10 s since build
   15063 ([SERVICE_PRESHUTDOWN_INFO](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_preshutdown_info)),
   too short for a GiB write; plain shutdown gets about 20 s, so it is not the path
   ([HandlerEx](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nc-winsvc-lphandler_function_ex), Remarks).
   `ScmService::restart` today waits 30 s (`STOP_WAIT`) for the stop inside the manager call; it
   answers once the stop is accepted and a thread waits (budget plus a margin) and starts the
   service, its failure going to the record of who acted: the same meaning as systemd's job.
4. **The clients stop saving under the manager.** The GUI and `pai server stop` call the save only on
   the local backend (macOS); under the manager the instance does it, and a second save would write
   the same GiB twice. The GUI's stop already waits `runstate::STOP_GRACE` (120 s) for the unit to
   leave `Deactivating`; a longer save shows as "still running", then settles.
5. **The bff: no change of limits.** `POST stop|restart` stays a job submission under the 5 s
   `MANAGER_TIMEOUT`; the save shows as `deactivating` in `GET /api/instances`, which the fe already
   polls. The longer limit `PLAN.md` step 10 item 9 asks for is not needed for 9b.

**Budget** (a preference; no save time is measured): 240 s for the save, `TimeoutStopSec=300` (250 since "Amendment: a stop that ends after the save") and a
preshutdown timeout of 300 s, so llama-server keeps a minute to exit after the save. A stop, a restart
and a reboot can then wait up to five minutes while a snapshot is written. The first run on a real
machine should time a save (the size: about 4.4 GiB at 128k tokens, `AGENTS.md`) and set the value
from it.

**Trust and failure.** The save crosses one boundary, loopback HTTP from the service's account to its
own llama-server, unauthenticated as today (the framework passes no `--api-key`; a preset carrying
`api-key` would make the children refuse the save with 401, logged, the stop going on). It sends no
secret. A local process that took the port after a crash could answer, but a crash leaves `$MAINPID`
unset (Linux) or ends the Windows loop before any save. Fails closed toward stopping: an unreachable
server, an error reply, a full disk or the budget passing log a line and the stop proceeds; a helper
that hangs anyway is killed by `TimeoutStopSec=` or by the preshutdown limit. The dump of a model that
failed is the previous one, untouched; the prune runs only over models that saved. The manager gains
no code path and no privilege; nothing new is reachable from the bff.

**Kept, moved, removed.** Kept: the save's semantics (every `loaded` model, slot 0, prune), the
restore in the clients, the protocol, the bff's limits. Moved: `save_all` and the HTTP client to
`pai-core`. Added: `pai-manager save-slots <id>`, the unit's `ExecStop=` and `TimeoutStopSec=`, the
Windows preshutdown handling and timeout, the asynchronous Windows restart. Removed: the clients' save
under the manager.

**As built** (reviewed 2026-11-16 against the code; Linux and the core tested, every Windows part
type-checked only, never run on Windows, and the save never run against a real llama-server).

1. **Core** (`pai-core` `slot_save.rs`, `http.rs`): `save_all(port, dir, budget)` with one deadline
   for the whole run (each request's connect, write and every read get what is left), the
   `<stem>.llamastate-partial` name renamed on success and removed on failure, `slot_target(args)`
   reading the last `--slot-save-path` and `--port` in their space form. `SAVE_BUDGET` (240 s) is the
   one constant every caller passes, `pai-app`'s wrapper included. A missing state folder saves
   nothing. The prune keeps the dump of every model the server reports loaded, saved or not.
2. **Linux**: the unit has `ExecStop=<manager> save-slots %i` and `TimeoutStopSec=250` (300 before "Amendment: a stop that ends after the save")
   (`xtask/src/linux/system_files.rs` `instance_unit`). `save-slots` reads `$MAINPID` and its
   `/proc/<pid>/cmdline` (`manager.rs` `save_slots_target`), writes one stderr line per model saved or
   failed (the unit's journal), always exits 0; off Linux it refuses.
3. **Windows instance** (`windows/entry.rs` `instance_main`): accepts Stop and Preshutdown while
   running (`controls_accepted`, `ends_instance`), reports `StopPending`, saves on a worker thread
   with the target from the spawned `Command`'s args, raises `dwCheckPoint` every `STOP_TICK` (2 s)
   under a `STOP_WAIT_HINT` of 10 s, writes one line per model to `llama-server@<id>.log`, then kills
   the child. The manager's own service accepts Stop only (`manager_controls_accepted`,
   `ends_manager`): it has nothing to save and is simply ended at a shutdown.
4. **Windows preshutdown timeout**: `PRESHUTDOWN_TIMEOUT` (300 s, `ChangeServiceConfig2W`) is set at
   creation and at each sync (a refusal is that instance's sync failure), and again at every start,
   where a refusal is ignored so an older service still starts.
5. **Windows restart** (`windows/scm.rs` `restart`): it answers once the stop is accepted; a
   detached thread polls the state up to `RESTART_STOP_WAIT` (300 s) and starts the service. A
   per-instance `RestartGate` (a generation counter, `windows.rs`) keeps it honest: `stop` raises the
   generation before `ControlService`, `restart` takes a new one after its own stop, and the thread
   starts only while its generation is current, so a Stop or a newer Restart during the wait stands
   and the stale thread records nothing. A start that fails, or a stop that outlasts the wait, is one
   line `action="restart_start" target=.. outcome=..` on the manager's action log (the same
   `FileActionLog` as the manager's records, shared by `Arc`; its own action name, since the `restart`
   call was already recorded). The thread dies with the manager process: a manager stop (an
   upgrade, `Stop-Service`) during the wait leaves the instance stopped, with no record.
6. **Clients**: `server_control::client_saves_snapshots` is true only for `Backend::Direct`; the
   `pai control stop|restart` save only then (the GUI's stop worker and `stop-and-close` went in
   2.99.1, GR3 and GR7a; the MSI's graceful stop runs `pai control stop`). The restore after a
   start is unchanged (slice 9d).

Departures, all accepted: the timeout set again at start (harmless redundancy for services an
older build created); the action log as the sink of the deferred failure; the manager service's
Stop-only rule, which the design left unsaid.

**Open after 9b.** (i) Closed by 9d-4: under the manager the client restores nothing after a restart.
(ii) The MSIs stop instances with `Stop-Service` (`installer/msi-stop-instances.ps1`,
`msi-remove-instances.ps1`), which waits for the stop, so a repair, upgrade or uninstall can now
wait up to the budget while snapshots are written. (iii) The first real run times a save and sets
`SAVE_BUDGET` and the 300 s limits from it.

Then the docs agent updates "Conversation snapshots" and "Through the manager" in
`crates/README.md`, `installer/AGENTS.md` (the preshutdown timeout) and the contract line.

**Then, slice 9d**: the restore at the instance's start, below ("The restore at the instance's start").

### Amendment: a stop that ends after the save (PLAN.md step 1, "A stop that hangs"; decided 2026-12-02)

**What was seen.** Three Linux stops (2026-11-23, 2026-11-25 twice) ran out `TimeoutStopSec=300` and
systemd sent SIGKILL. Each time the router's child had exited (force-killed by the router's monitor
about 10 s after the stop's SIGTERM), and the router sat in D state, its stack `do_swap_page ->
folio_wait_bit_common`: paging its swapped-out heap back in (411 to 414 MB swap peak) on a busy disk.
A stop with less memory pressure ended in 1 s.

**Where the time goes** (read in llama.cpp v1.1.0, `tools/server/server.cpp` and `server-models.cpp`).
On Linux `run-instance` execs llama-server, so the unit's main process is the router itself. The unit
runs `ExecStop=save-slots` first, then systemd sends SIGTERM to every process of the cgroup
(`KillMode=control-group`, the default). The router's handler only stops the HTTP server; `main` then
runs `clean_up` (`server_stream_session_manager_stop`, `unload_all`, which waits for every child, the
monitor force-killing one after its `stop-timeout`, 10 s by default, `DEFAULT_STOP_TIMEOUT`;
`mcp_mgr.shutdown`; `llama_backend_free`), returns, and the C++ runtime runs the static destructors of
the GPU runtimes. Each of those touches the router's heap; with that heap in swap and the disk busy,
every touch is a page fault that waits on the disk. A second SIGTERM is `exit(1)`, which still runs the
destructors. Nothing the router does after SIGTERM matters to us: the snapshots were written by
`save-slots` before it, the children are told to exit by the same SIGTERM, and the kernel driver frees
GPU memory when the process dies. `TimeoutStopSec` bounds each `ExecStop=` AND the wait after SIGTERM
(systemd.service(5), "TimeoutStopSec="), so a stop can last 300 s of save plus 300 s of cleanup.

**Options.**

| Option | What it does | Costs and risks |
|---|---|---|
| A. A shorter `TimeoutStopSec` | systemd kills sooner | The same value bounds the save (`SAVE_BUDGET` 240 s): a short one cuts the snapshots. Rejected. |
| B. `KillSignal=SIGKILL` in the unit | no cleanup at all | Kills children with no exit command, and every stop ends with the unit `failed` unless SIGKILL is a clean status; changes the engine's package (only a llama.cpp install deploys it, which restarts every instance). |
| C. `save-slots` ends the stop: after the save it sends SIGTERM to `$MAINPID`, waits a grace for the cgroup to empty, then sends SIGKILL to what is left | the save keeps its 240 s; the cleanup gets a bounded grace (30 s: the router's 10 s child stop plus margin) instead of 300 s; a healthy router exits on its own within the grace and is never killed | Core's binary only, so it deploys with the framework's packages (the standing go-ahead) and works under today's unit. A router that is killed still leaves the unit `failed` (as today) until the unit marks SIGKILL clean (slice S2). Signalling is allowed: `ExecStop=` runs as `User=private-ai`, the router's and its children's user (kill(2)). |
| D. A patch: the router `_exit`s after `unload_all` (log flushed), skipping `llama_backend_free` and the destructors | removes the teardown work that pages in | A rebase at every llama.cpp release; does not cover `unload_all` and the HTTP stop, which also touch the heap; the trace does not show which user frame faulted, so it may not be enough. Kept as the follow-up if S3's journals show the grace's SIGKILL at most stops. |
| E. `run-instance` stays the parent (no exec) and handles SIGTERM | full control, the Windows shape | `$MAINPID` becomes ours: `save-slots`' target, `wait-ready` and the drift read all change; the most work for the same outcome as C. Rejected. |
| F. `MemorySwapMax=0` on the unit | the router's heap is never in swap, so cleanup is fast | cgroup-wide: a model's anonymous host memory (KV or experts on the host with `--no-mmap`) can no longer swap, so pressure turns into an OOM kill of a serving model instead of a slow stop. A policy only the user can choose; not part of the fix. |

**Decision (user, 2026-12-02): systemd's own two windows, no new code in the manager.** The first
proposal (C, the save-slots stepper with its own grace) put the save and the grace inside the one
`ExecStop=`, where `TimeoutStopSec` bounds them together; the user chose instead to let systemd's two
separate windows do the work (systemd.service(5), "TimeoutStopSec=": it bounds each `ExecStop=`
command, then, separately, the wait for the service after SIGTERM). `save-slots` keeps doing only the
save, inside its `SAVE_BUDGET` of 240 s (`crates/core/src/slot_save.rs`); the instance unit's
`TimeoutStopSec` goes from 300 to 250 s, so the save keeps 10 s of margin in the first window and a
router that has not left 250 s after its SIGTERM gets systemd's SIGKILL, not 300 s after. It does not
make a thrashing router exit without a kill: no design short of D does, and D is not sure to. No llama.cpp
patch, no `MemorySwapMax=0` (user, the same day). The trust boundary does not move. Windows is
unchanged: `instance_main` already saves, then kills the child.

**Slices.**

- **S2, the unit (xtask, the engine's package).** `instance_unit` carries `TimeoutStopSec=250` and
  `SuccessExitStatus=SIGKILL` (systemd.service(5), "SuccessExitStatus=", its Example 1), so the
  kill leaves the unit inactive, not failed. Done when the xtask test that pins `TimeoutStopSec=`
  reads 250 and a test reads `SuccessExitStatus=SIGKILL`, and a test pins `SAVE_BUDGET` below the
  unit's `TimeoutStopSec`. Side effect, accepted: any SIGKILL of the router (another process's
  `kill -9`) also counts clean, so `Restart=on-abnormal` will not restart after it; a crash (SIGSEGV,
  SIGABRT) and an OOM kill (systemd's own `oom-kill` result) are unchanged. It ships in llama.cpp's
  package, so it lands with the next engine install, UL0's single restart at the latest.
- **S1, the save-slots stepper: dropped** (user, 2026-12-02), with its 30 s, then 120 s, grace.
- **S3, the check, read in UL0's restart (user, 2026-12-02).** `journalctl -u llama.cpp@default
  --since -10min` after that restart. Expected: the snapshot lines, then the stop, with at most a
  `State 'stop-sigterm' timed out` and a SIGKILL 250 s after the SIGTERM, never 300; `systemctl status
  llama.cpp@default` shows the unit inactive, not failed. If the kill shows at most stops, D comes
  back as a proposal.

Out of scope here: the 9-minute start under the same pressure (backend probing or disk), its own
finding in step 1.

### The restore at the instance's start (step 10 slice 9d): designed 2026-12-03, built (9d-1 to 9d-5; Windows type-checked only)

Requirement (user, 2026-11-16, replaced in part 2026-12-03): under the manager every start of an instance (boot,
the web's Start, `pai`, `systemctl`) restores snapshots, only when the launch carried `--slot-save-path`
(`SaveStateOnShutdown`). "Which models start at boot is specified in the instance profile" (user, 2026-12-03):
the restore decides nothing about what is loaded. Every model the router loads at startup
(`load-on-startup` in its entry) gets its own dump back, if there is one and it matches; no other model is
loaded, and its dump is left. macOS keeps the client's restore (the newest dump).

**What changed since the 9b text** (checked 2026-12-03, llama.cpp v1.1.0):
- The state folder is the launch's, `<state root>/<instance id>` or the profile's `StateDir`; after M8 the id is
  the generated one. `slot_target` reads the real one from argv, so nothing here depends on ids. A `StateDir`
  shared by two instances mixes their dumps, as today.
- The dump is named by the SERVED name (`assign::render_profile`: the profile's name, else its id), sanitized.
  Renaming a profile orphans its dump. Two served names may sanitize alike: such a dump is refused as ambiguous.
- The client matched dump names against its own pool; the service account matches them against the running
  router's `GET /models`, which is what can be restored and needs no read of the pool.
- Other models load lazily. `POST /slots/0?action=restore` would load an unloaded one (`proxy_post`,
  `is_autoload`); `&autoload=false` makes the router answer 400 instead, and so the restore always sends it.
- `status.preset` is TEXT, the `[name]` section `common_preset::to_ini` writes, not a JSON object; values are raw, so
  `load-on-startup` is read with `pai_core::flags`' rule (llama.cpp's four truthy values), the pool's `[*]` included
  by the router's cascade. The router starts those loads after its setup, so they may still read `unloaded`
  when `/health` first answers 200.
- llama-server refuses a wrong magic or version, a truncated file, a prompt over the slot's context and invalid
  tokens, then CLEARS the slot (400). It cannot tell other weights of the same shape: the old KV would silently serve a
  different model. Two other faults lose a good dump: a stop after a failed or unused load saves 0 tokens
  over it (`save_one` accepts `n_saved` 0), and the prune deletes the dump of a model still `loading` (a stop
  during a restore).

**Who runs it, Linux.** Options:

| Option | For and against |
|---|---|
| A. `wait-ready`, once ready, starts `pai-manager restore-slots <id>` and exits without waiting | The start job ends when it does today; every kind of start is covered; same user and cgroup, so `KillMode=control-group` ends it; today's unit, so only the framework's `-core` ships it. Recommended |
| B. `wait-ready` (or a second `ExecStartPost=`) waits for the restore | Holds `activating`, `llama.cpp.target` and the web's state for a whole load, and `TimeoutStartSec` (abnormal, so restarted) bounds it. Rejected |
| C. `run-instance` forks before its exec | Rejected for `wait-ready` already; leaves llama-server a child it does not know |
| D. A unit of its own ordered after the instance, or the manager | Engine package, or boot and `systemctl` not covered, and root doing it. Rejected |

systemd kills what `ExecStartPre=` forks before going on (systemd.service(5)) and states no such rule for
`ExecStartPost=`; that the helper survives was checked on this node (2026-12-03, 682dac9c, a transient user unit).

**Windows.** `instance_main` starts a thread after the spawn: `GET /health` every 2 s for at most 10 min, then the
same restore, its lines to `llama-server@<id>.log`. The stop path does not join it: the child's kill
breaks its request and the process ends. The service is `Running` before it, as today.

**The restore** (`pai-core` `slot_restore.rs`, the transfer moved from `pai-app`, which keeps macOS's call):
`restore_startup(ep, dir, budget) -> (Vec<Transfer>, Vec<String>)`; mtimes choose nothing.
1. `GET /models`: the models with `load-on-startup`, in the router's order, whose `dump_file_name` is a regular file in the
   folder. None is silent and ends at once. A name two LISTED ids share is one line and not restored.
2. Each is judged by its sidecar (3) before any wait; the rest are pending. Then `GET /models` every 2 s: a pending model
   that reads `loaded` is posted (4), one at a time, so whichever loads first goes first and a slow one holds up
   no other; a failed load or `sleeping` is one line and dropped (a failed load reads `value` `unloaded` with
   `status.failed` true, `server-models.cpp`: there is no status named `failed`); `unloaded` (not started yet) and `loading` wait. Ends
   when nothing is pending or at the budget, one line per model left.
3. The sidecar `<stem>.llamastate-from`, written by the save, must equal the one computed now; missing or
   different is one line, nothing asked. It holds, from the router's `status.preset` in `/models` (present for an
   unloaded model too), the values of `model`, `hf-repo`, `hf-file`, `model-url`, `lora`, `lora-scaled`,
   `control-vector`, `control-vector-scaled`, and the keys beginning `rope-` and `yarn-`, and the size and mtime of each
   local file these name (a split model: its first shard). Sampling, context, cache types and placement are left out:
   changing them and restarting is the normal use, and llama-server itself refuses what no longer fits. So a
   dump from before 9d is not restored, once.
4. `POST /slots/0?action=restore&autoload=false`, with what is left of the budget: 900 s, one deadline for the whole run,
   loads included (`TRANSFER_TIMEOUT` today, a guess; measured with the save in 9b's open point iii). An error is one
   line, the dump stays for the next start and the next model goes on. A POST that hangs takes the rest of the budget (accepted).

**Save-side changes** (`slot_save.rs`): a save of 0 tokens removes its partial, keeps the old dump and is reported as
neither saved nor failed; models with `load-on-startup` are saved first (the budget goes to dumps a start will read), the other
loaded ones after, as today; the prune keeps the dumps of every model `loading` and of every listed model with
`load-on-startup`, loaded or not (one evicted before the stop gets its older dump back); an unloaded one without it is pruned as today; the old sidecar is removed before the dump's
rename and the new one written after it (temp, rename), so a crash leaves a dump with no sidecar, not restored;
the prune drops a sidecar whose dump it drops.

**Failure and races.** Nothing here can fail or delay a start: the helper always exits 0 and its spawn failing is a
line. A stop meanwhile: the model `loading` has no slot and its dump is kept; a restore being read finishes first
in the child's task queue, then the save runs inside its 240 s; SIGTERM ends the helper with the cgroup. A
client of a model that answers before its restore keeps the slot busy and the restore waits its turn, then replaces that slot: that new
conversation's cache is lost, not its answer (accepted). An automatic restart after a crash restores the last clean
stop's dump (older, harmless: the prompt is compared token by token). Two starts cannot run two helpers: the old cgroup is
emptied first.

**Trust.** Loopback (or the instance's own address) HTTP from the service account to its own router, as the
save. No new verb, right, port or file outside the state folder. A dump is written only by that account; whoever
can write there already feeds llama-server. Same-user processes could race a port after a crash, as in 9b: they would
receive a file name, never the dump. Unlike the save's lines, the sidecar holds paths: it stays in the folder, not in the log.

**Accepted limits.** Slot 0 only, so `parallel` above 1 may save and restore another conversation than the last.
The restore loads nothing, so the instance's VRAM is what it is without it. **A lazily loaded model gets nothing**, now or at its
later load: its dump is written at a stop and read only if the profile later loads it at startup. Restoring at a lazy
load is not cheap in the framework: something resident would watch the router's model states and race the very
request that caused the load, which wants slot 0 first; it belongs in llama.cpp. Not now. The embedder here has no `--slot-save-path`, so nothing changes on this node today.

**What the clients drop.** Under the manager `pai control start|restart` restore nothing (`snapshot_after_start` behind
the same gate as `snapshot_before_stop`, `client_saves_snapshots`); this closes 9b's open point (i).

**Packages.** Framework only (`-core`, `pai`): the standing deploy covers it and no instance restarts. The unit is
untouched. A running instance gets 9d at its next start, the new save at its next stop.

**Slices** (test first).
- **9d-1, the save** (`pai-core`): the 0-token rule, the prune's `loading` rule, the sidecar. Tests on the fake server of
  `slot_save_tests.rs`: 0 tokens leaves the old bytes; a `loading` model's dump and an unloaded startup model's survive a prune, an
  unloaded other's does not; a startup model listed second is saved first; the fake's `status.preset` is INI text; sidecar content,
  order (a failed rename leaves none) and prune.
- **9d-2, the restore** (`pai-core`): tests: two startup models both restored, the one `loaded` first posted first; a model without the
  flag never posted, dump left, `[*]`-style truthy values read; no dump silent with one request; ambiguous, no sidecar
  and changed weights (size, mtime, `lora`) each send no POST; a changed `temp` or `ctx-size` still posts; `unloaded` then
  `loading` then `loaded` posts once; every POST carries `autoload=false`; a 400 or `failed` does not stop the next and
  its dump stays; a model that never loads ends at the budget.
- **9d-3, Linux** (`pai-manager`): `restore-slots <id>` (argv through `$MAINPID`, as `save-slots`; always 0) and its launch by
  `wait-ready` after a 200 only, through a seam. Tests: the parser; ready with the flag launches once and does not
  wait; no flag, a deadline and a failed launch do not change `wait-ready`'s exit code; off Linux it refuses.
- **9d-4, the client and Windows**: the gate (`pai-cli`: under the manager no request and no text; Direct restores as
  before); `instance_main`'s thread, the loop a pure function tested here, the call type-checked. Texts in `cli.toml`.
- **9d-5, the check** (the user's go-ahead), then the docs agent.

**What can be tried without the GPU** (approved by the user, 2026-12-03, if it takes little memory). The `embedding` instance
(39740683) runs without `--slot-save-path`: its next ordinary restart must read the same. The round trip runs on the CPU, as
the user, outside the manager, with the Qwen3-Embedding 0.6B Q8_0 already on disk (639 MB) as a plain completion
model in a one-section preset: `load-on-startup = true`, `ctx-size = 512`, `parallel = 1`, `ubatch-size = 64`,
`device = none`, `fit = off`, no `embeddings`. Memory, estimated: 639 MB of weights, mapped and reclaimable, about 60 MB of KV (28
layers, 8 KV heads of 128, f16, 512 tokens) and the buffers and two processes, about 1 GB in all; hold it to 2 GB with
`systemd-run --user --scope -p MemoryMax=2G -p MemorySwapMax=0`, with `HIP_VISIBLE_DEVICES=-1`, `CUDA_VISIBLE_DEVICES=` and
`GGML_VK_VISIBLE_DEVICES=` so no GPU is opened (check with `--list-devices` first, and stop if one shows). Steps: one completion of
about 200 tokens; `MAINPID=<pid> pai-manager save-slots x`; stop, start; `MAINPID=<pid> pai-manager restore-slots x`; the same
prompt again reports its tokens as cached; then `touch` a copy's weights (a second run on a copy, the models folder is never
written) and the restore refuses. Run 2026-12-03 as written (llama.cpp 1.1.0+pai4, framework 2.99.3 at 9d-4, `--list-devices` none, peak 229 MB in the scope): 181 tokens saved and restored (19 MiB, each call under 10 ms, the file in the page cache), the same prompt again took 161 of its 162 tokens from the cache; the same through `wait-ready`, which started the helper itself; after a `touch` of the weights' copy the restore refused in one line and the dump stayed. The helper's survival after
`ExecStartPost=` is done (682dac9c). Not checkable here: the save's and
restore's time on a real conversation, Windows.

Sources: systemd.service(5), systemd.kill(5); llama.cpp v1.1.0 `tools/server/server-context.cpp` (SLOT_SAVE,
SLOT_RESTORE), `server-models.cpp` (`proxy_post`, `get_router_models`), `src/llama-context.cpp`
(`state_seq_load_file`).

### Saving the server file from the web (step 10 slice 8)

Designed 2026-11-16, proposed. `PUT /api/instances/{id}/server`, body `{revision, values}` as
`fe/briefs/api-contract.md` words it: 200 `{revision, running}`, 422 `{key, args, field}`, 409
`server-changed-elsewhere`.

**What exists** (at design time). The read (`crates/bff/src/server.rs`) sends `revision`, the unkeyed
64-bit FNV-1a of the whole text, `OpencodeApiKey` included. The manager's `write_file` (`service.rs`)
takes `configure`, holds the `writing` mutex, runs `checks::server_file` and the address check, and
writes atomically; it has no notion of a revision, and the GUI and `pai` write last-writer-wins. The
render of a whole file from values is in `pai-core` (`server_cfg::render_for`); the thread limit check
was in `pai-app` (`server_cfg::check`), which the bff does not link; slice 2 moved it to `pai-core`.

**The key oracle, as it stands.** Every reader of the revision is a signed-in `pai` member whose read is
never withheld, so the same response already carries the key in `values`: today the hash leaks nothing
the reader lacks. It still must go: an unkeyed function of the key is an oracle for any later reader of
the revision without the key (a log, a director view, a future non-administrator), and FNV makes
no claim to resist an adversary ([draft-eastlake-fnv](https://datatracker.ietf.org/doc/html/draft-eastlake-fnv),
section 6: "No assertion of suitability for cryptographic applications"; its section 2.2 adds that a
secret offset basis is learnt by anyone who sees an output for a known input, so a secret prefix does
not make it a MAC).

| Option for the revision | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. A keyed PRF of the whole text, the key a per-process random secret of the bff** | `siphasher` (SipHash-2-4, 128-bit key: [docs.rs](https://docs.rs/siphasher/1.0.1/siphasher/sip/struct.SipHasher.html); already in `Cargo.lock` through usvg), 16 bytes from `getrandom` (already a bff dependency) at router construction | A bff restart makes every open form stale: one 409 and a Reload. Detects every change, the key's included | **Chosen** |
| B. An unkeyed hash of the text with the key's value left out | None: stable across restarts, computable by the manager too | Misses a change of the key alone: a form opened before another administrator changed the key sends the old key back (the fe returns values as read), and the save silently reverts it | Rejected |
| C. A keyed hash with a persistent secret | A secret file the sandboxed bff must own (it has no writable state today) and protect | More state for one avoided Reload per bff restart | Not now |

SipHash is a keyed short-input PRF by design
([Aumasson, Bernstein, "SipHash: a fast short-input PRF"](https://www.aumasson.jp/siphash/siphash.pdf));
HMAC-SHA-256 would also do but needs the `hmac` crate, new to the lock. Preference: SipHash. The
revision stays an opaque 16-hex-digit string, so the fe changes nothing.

**Where the compare-and-swap happens.** A bff-only compare (read, compare, write) leaves a window
between its read and its write in which a GUI or `pai` save, or a second web tab, is overwritten
silently. Closing it needs the compare under the manager's `writing` mutex. Since a keyed revision
cannot be checked by the manager, the two are split:

1. the bff, at the PUT, reads the file (`ReadFileAs`), computes A on that text and answers 409 when it
   is not the body's revision (covers everything up to that read, a bff restart included);
2. it then calls the new **`WriteFileIfAs(principal, name, contents, expected)`**, `expected` being the
   text it just read; the manager, under `writing`, reads the file and refuses **`Changed`** (nothing
   written) when it is missing or differs byte for byte from `expected`, else runs `write_file`'s
   checks and write. The plain text crosses only the bff-to-manager boundary, which already carries it.

| Option for the manager side | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **`WriteFileIf` and `WriteFileIfAs`, `expected` the whole text, protocol 2** | Two methods per face (the plain form for symmetry with `acting_for`'s name mapping, and for the GUI to adopt later), one error name, one `ManagerClient` method with a default body so the fakes do not change | None found: an old manager answers `UnknownMethod` or `BadRequest`, never an unchecked write | **Chosen** |
| An `expected` field on `WriteFileAs` | Fewer methods | An older pipe server ignores the field and writes unchecked (the reason the principal travels in the name) | Rejected |
| No manager compare | Nothing | The window above | Rejected |

`WriteFileIf` takes no `keep_api_key`: its caller sent the text it read whole. A reader the key was
withheld from would always get `Changed` (its text is blanked); no such caller exists, the bff's reads
being a principal's. The `writing` mutex already orders every write, so the compare is atomic against
any manager write; a hand edit of the file as root is outside every guarantee, as today.

**The API key in a save.** Every web read carries the key, so the body's `OpencodeApiKey` is the
value to write: a string sets it, `null` unsets it. The bff writes with no `keep_api_key`. `withheld`
no longer matters for the web: the manager never withholds a principal's read, and the fe treats a
withheld document as a failed read, so no save can start from one. The bff's `withheld` handling in
`document` stays (harmless, and the contract field), not extended to the PUT.

**The bff's steps for a PUT**, each failure answered before the next step:

1. session (401 `session-required`); body `{revision: string, values: object}` with each value the
   type the read gives, else 400 `server-malformed` (new key, as `boot-malformed`);
2. values to a `ServerConfig`: base URL through `server_cfg::normalize_base_url`, a blank `ModelsDir`
   or `StateDir` unset;
3. the checks the manager cannot run for it: `server_cfg::check` moves from `pai-app` to `pai-core`
   (`pai-app` keeps calling it there) and the bff runs it with this machine's CPU count;
4. render with `server_cfg::render_for(cfg, true)` (the bff runs only where dirs are left unset);
5. `ReadFileAs`, the revision compare (409 `server-changed-elsewhere`), `WriteFileIfAs` (409 on
   `Changed`), the manager running `checks::server_file` and the address check again;
6. `Status(id)` (unguarded, as `/api/instances`) for `running`; 200 `{revision: A(contents),
   running}`, the written text being exactly `contents`. A failed status read after a done write is
   still 200, with `running: true`, so the fe says "restart to apply" rather than nothing
   (preference: the save is done, and the safe hint costs at most a needless restart).

Errors: a refusal (`ClientError::Invalid`, or the bff's own check) is 422 `{key, args, field}`, `field`
`args[0]` for `not-whole-number-in-range` and `comment-markers`, `ModelsMax` for the two
`load-on-startup-*` keys, `Hostname` for `bind-all-with-others`; `AddressInUse` is 422
`client-address-in-use` `[id]` field `Port`, `UnresolvableHost` 422 `client-unresolvable-host` `[host]`
field `Hostname`; `NotAuthorized` 403 `session-not-administrator`, the session ended (slice 9e);
`NoInstance`, `InvalidId`, `BadFileName` 404 `client-no-instance`; unavailable or past the 5 s
`MANAGER_TIMEOUT` 503 `client-unavailable`; anything else 502 `client-other`. A write is a small file
plus at most one name lookup, so the read timeout fits; once the write was asked, a timeout or a lost
manager answers 504 `client-timeout` (the file may or may not be saved; `PLAN.md` item 8), before
that 503, and the fe's Reload shows the truth. The PUT moves the session's idle deadline; the
same-origin guard and the 64 KiB body cap already cover it.

**ModelsDir after a save.** What exists: the instances' default folders are made by packaging (Linux
tmpfiles `d /var/lib/llama.cpp/models 0755 private-ai private-ai`, `engine_tmpfiles` in
`xtask/src/linux/system_files.rs`; Windows llama.cpp's MSI `ENGINEMODELSFOLDER`), and a save leaves an
unset `ModelsDir` unset, so the default case needs nothing. `ModelsDir` reaches llama-server only as
`LLAMA_CACHE` (`launch.rs`), and llama.cpp creates the parents of a download itself
(`common/download.cpp`, `create_directories`, v1.0.0) when the instance's account may. Creating a
custom path in the manager would mean root making a folder owned by the instance's account wherever a
`pai` member (or a compromised bff) names it, `/etc` included. **Recommendation: the save creates
nothing**; a custom folder is the administrator's to create with the right owner, as from the GUI under
the manager today. A missing custom `StateDir` stops the instance from starting (llama.cpp refuses a
missing `--slot-save-path`): a check for it is later work, not this slice.

**For the user to decide.** (1) Drop "ModelsDir created for the instance after a save" from slice 8
(recommended, above), or have the manager create a custom folder owned by the instance's account.
(2) Accept one 409 and Reload for an open form after each bff restart (option A, recommended), or pay
for a persistent secret (C).

**Trust boundaries.** Browser to bff: the session cookie, the same-origin guard; the revision tells the
browser nothing it was not sent. Bff to manager: the kernel's peer identity, the principal re-checked
in `pai` at the call; the manager runs every content check again, so a compromised bff can write what
a `pai` member could, no more. What fails closed: a bad body, any check, a stale revision and a
missing file write nothing; an old manager refuses the new method.

**Slices**, each test first, in order:

1. **Keyed revision (bff).** `revision` becomes SipHash-2-4 under a 16-byte key from `getrandom`,
   held by the router; `router_with_session` (tests) can pass a fixed key. Done when: the same text
   read twice through one router gives the same revision; two routers give different ones; the
   revision is not the unkeyed FNV-1a of the text; a text differing only in `OpencodeApiKey` gives
   another revision.
2. **`check` in `pai-core`.** `server_cfg::check` moves to `pai-core`, `pai-app` calling it from there.
   Done when its existing tests pass from `pai-core` and `pai-app`'s save still refuses `Threads`
   above the CPU count.
3. **`write_file_if` in the manager's core.** Done when unit tests in `service.rs` pin: the text equal
   to `expected` is written and checked as `write_file` does; a different or missing file is `Changed`
   with nothing written and the record's outcome `Changed`; the principal and `configure` gates run
   first, as `write_file`'s.
4. **The faces and the client.** Pipe `WriteFileIf`/`WriteFileIfAs`, D-Bus the same, error name
   `Changed`, `ClientError::Changed`, `ManagerClient::write_file_if` (default body `Other`),
   `DbusClient` and `PipeClient` (bound: the `As` form), `Version` protocol 2. Done when:
   `acting_for("alice").write_file_if(..)` sends exactly the `WriteFileIfAs` request and reaches the core
   with that requester; `expected` missing is `BadRequest`; over `manager_dbus_e2e` a stale `expected` is
   `Changed`; `Version` answers 2.
5. **The body to a file (bff, no manager).** A pure function from the JSON body to the rendered text
   or a 400/422 answer. Done when: a well-typed body renders the text `render_for(_, true)` gives; a
   string `Port` is 400 `server-malformed`; `Threads` above the CPU count is 422 with `field`
   `Threads`; a `;` in `ModelsDir` is 422 `comment-markers` field `ModelsDir`; a base URL ending in
   `/v1/` is stored without it; a blank `StateDir` is left unset; `OpencodeApiKey: null` writes no key.
6. **The route.** `PUT /api/instances/{id}/server`. Done when, against the fake manager: a fresh
   revision writes through `write_file_if` with the text read as `expected` and answers 200 with the
   revision a GET then returns; a stale revision is 409 with no write; the manager's `Changed` is 409;
   `Invalid` is 422 with the mapped `field`; `AddressInUse` 422 `client-address-in-use` field `Port`;
   `NotAuthorized` 403 `session-not-administrator` and the session ended; no session 401 and no
   connect; `running` follows the fake's status.

Then the docs agent updates `crates/bff/README.md` ("The server file of an instance", the PUT and the
revision), the contract (409 and 400 keys; `bind-all-with-others` is not among the 422 keys the fe
knows, so it shows as `api-other` until the fe adds it), "Through the manager" (the new methods) and
the pipe client's header.

### Saving a preset from the web (step 10 items 11b, 11c, 11d, 2h)

Designed 2026-11-16, built: `PUT /api/presets/{id}` is served (3eb24b2, its follow-ups 26f5413), as
`fe/briefs/api-contract.md` proposed it, for the web UI's brief `fe/briefs/02h-preset-save.md`; with it
the switch `PUT /api/presets/{id}/enabled`
(item 11b). The user decided (2026-11-16): the save changes only the edited lines and keeps the rest
of the preset files byte for byte; body `{revision, values}` with only the changed keys (a string
sets, `null` removes), 200 `{revision, running}`; Fit to VRAM stays editable (the fe checks its value,
the manager does not); MoE CPU layers and MoE cache stay read-only on the web. The user also allowed
(same day) rewriting the whole section, as the configurator does, if in place is too costly: weighed
below.

**What existed when this was designed.** No preset route in the bff (items 11 and 11c open). `pai-core`
`ini::text` has `replace_key` (first occurrence, key matched in any letter case, the line rewritten as
`key = value` with its own line ending; a missing key appended after the section's last non-blank
line), `section_text`, `replace_section` and `delete_section`, but no key removal. The readers
(`ini::parse_sections`, `checks.rs` `RawSection::get`) take the LAST line of a key, exact case;
llama-server does the same (`parsed[section][key] = value`, `common/preset.cpp:243` in the v1.0.0
clone), treats keys as exact case (an unknown spelling is "not recognized", `:326-330`) and starts a
section afresh at a repeated header (`parsed[current_section] = {}`, `:238`). The configurator's save
renders the whole section from its `Preset` struct (`pai-app` `presets::render_section`, about 400
lines with the reader and `validate_for_save`); the struct has no slot for a key it does not model.
The manager's `check_contents` (`manager/service.rs`) runs `checks::presets_file` (or
`presets_disabled_file`) and `preset_ids_free` against the files on disk, under the `writing` lock,
for `WriteFileIf` as for `WriteFile`; `presets_file` checks every section that is
not in the old file with identical lines, so an edited section is checked whole and the untouched
ones are not.

**In place or the whole section.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. Edit the changed lines in place** | Two `ini::text` helpers (about 60 lines with the duplicate rule below) and one pure bff function applying `values` | An edited line is rewritten whole, so an inline comment on that line goes (said in the docs); nothing else moves | **Chosen** |
| B. Render the whole section, as `pai-config` | The `Preset` reader, `render_section` and the prunes must reach the bff: move about 1000 lines from `pai-app` to `pai-core`, or link `pai-app` (whose build script needs a llama.cpp clone); the fe would send a whole document instead of changes | Drops comments and every key the struct does not model (a llama-server option set by hand is lost silently), rewrites spellings the page shows ("Written as 0"), so untouched values change; breaks the user's first decision | Rejected |

A is both the smaller change and the one that keeps the user's decision; B is no fallback worth
keeping open.

**(a) The revision covers the section, not the file.** The manager's compare-and-swap compares whole
files, but that is the bff's guard for the window between its own read and its write; the revision is
the guard for the window between the page's read and the save. They can differ:

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **Section: SipHash-2-4 under the bff's per-start key of `<file name> LF <section text, trailing blank lines cut>`** | The same function as the server file's, over `ini::text::section_text`; the file name in the input so a switch between the page's read and the save is a change | None found: the bff applies the edit to the file as it reads it at the PUT, and the manager re-checks the section and the file-wide rules (the load-on-startup count, unique ids) against the files at the write | **Chosen** |
| File text, as `server.rs` | Nothing new | Every save of another preset in the same file, or a switch of another preset, gives this page a 409 and a Reload: spurious with many presets in one file | Rejected |

Trailing blank lines are cut because `replace_section` appending a new section after the last one
rewrites the blank lines before it. A bff restart still makes every open page stale (one 409, as for
the server file). Item 11c's GET sends this revision; 11c's "hash of the file text" is replaced.

**What the read's `values` are** (recorded 2026-11-17, as built in 36a892d): `GET /api/presets/{id}`
gives each key as `ini::parse_sections` reads it, the value cut at the first `;` or `#` and trimmed,
the last line of a key winning; not the raw bytes. That is what llama-server reads too (its preset
PEG ends a value at `[;#]`, `common/preset.cpp:201-202` in the v1.0.0 clone), so the page shows what
the engine gets. The save needs nothing more for it: an unchanged field is never sent, so a line with
an inline comment stays byte for byte; a changed one is rewritten whole (its comment goes, as said
above); `set_key`'s equal-value case compares with the same reading, so a value re-sent unchanged
writes nothing; and the revision hashes the raw section text, so an edit to a comment alone between
the read and the save is a 409, which is correct (the file changed) and costs one Reload.

**(b) The key-removal helper and the duplicate rule.** Two transforms in `pai-core` `ini::text`,
both matching a key line as `replace_key` does (`line_starts_with_key`: any letter case, never a
comment line, never a longer key such as `ctx-size-draft` for `ctx-size`), only inside the named
section:

- `remove_key(content, section, key) -> String`: every line of that key removed, its line ending with
  it; every other byte kept. No line of the key: the text unchanged.
- `set_key(content, section, key, value) -> String`: exactly one line of the key remains, at the
  first occurrence's place. The rule as built (59eaf68, set by the coordinator where this design was
  silent; reviewed and accepted 2026-11-17 with one change): a key the section holds once, whose value
  read as `parse_sections` reads it (after the first `=`, trimmed, cut at the first `;` or `#`)
  equals `value`, leaves the text byte for byte (indentation, spacing, inline comment kept); a
  differing value rewrites the line whole as `key = value` with the line's own ending (none on an
  unterminated last line); a key occurring more than once is always collapsed onto the first
  occurrence, even when every copy holds the value; a missing key is appended as `replace_key` does.
  **The change (slice 1b):** the byte-for-byte case applies only when that one line spells the key in
  the exact case given. `CTX-SIZE = 4096` set to `4096` is today left as it is, and llama-server
  refuses that spelling (`common/preset.cpp:326-330`), so a save that "sets" the key would leave a
  preset that does not start while answering 200; rewritten, it becomes `ctx-size = 4096`. Why the
  rest is right: the equal case is what keeps an unchanged key's spelling and comment when the fe
  re-sends a value already on disk (a second tab saved it first), and the bff then writes nothing.

Which occurrence an edit touches: the first keeps its place, every other goes, so the value written
is the one every reader takes. The bff normalizes, it does not refuse: a duplicate is a hand-edit
the web cannot otherwise mend, and llama-server already reads only the last line, so removing the
earlier ones changes nothing it reads, and the user saw the last value on the page. A line of the key
in another letter case (`CTX-SIZE = 1`) counts as an occurrence and goes too; llama-server refuses it
anyway (`:326-330`). A section repeated in the file (two `[X]` headers, any case) is not mended: the
bff edits the first, and the manager refuses the write with `preset-name-taken` (`preset_sections`),
a 422 without `field`.

**The body and what the bff refuses before the manager.** 400 `presets-malformed` when the body is not
`{revision: string, values: object}`, a value is neither a string nor `null`, a set value is empty
after trimming spaces and tabs (removing is `null`), holds a control character other than tab (CR and
LF included: they would end the line), or a key is not in the list of web-editable keys below
(matched in exact case: `CTX-SIZE` in a body is 400, since llama-server knows keys only in their own
case). The list is built once for all of 2h.1 to 2h.9, so the route needs no change per sub-slice.

**The web-editable keys** (corrected 2026-11-17; the earlier text pointed at "brief 02h's table
133", which lists about 20 keys by kind of control, not the list). **The rule:** every key
`pai-app` `presets::render_section` can write (75 keys, `crates/app/src/presets.rs` 1735-2116 at
59eaf68), minus the ten that no 2h sub-slice enables. That equals the keys of brief 02e's field
tables 92, 93, 96, 97, 98, 101, 102, 107 and 112 (the controls 2h.1 to 2h.9 enable), minus the same
ten; checked key by key on 2026-11-17, the two sets agree. **65 keys**, by card (each written by
`render_section` at the line given):

| Card (02e table) | Keys | Written at |
| --- | --- | --- |
| Resource / context (92) | `ctx-size`, `parallel`, `kv-unified`, `kv-unified-per-slot`, `batch-size`, `ubatch-size` | 1874, 1902, 1910-1913 |
| Embeddings (93) | `embeddings`, `pooling` | 1922, 1924 |
| KV cache (96) | `cache-type-k`, `cache-type-v`, `flash-attn`, `cache-ram`, `cache-reuse`, `ctx-checkpoints`, `checkpoint-min-step` | 1934-1936, 1942, 1949, 1956, 1957 |
| Sampling overrides (97) | `temp`, `top-k`, `top-p`, `min-p`, `repeat-penalty`, `presence-penalty`, `backend-sampling` | 2095-2100, 2109 |
| Advanced (98) | `load-on-startup`, `chat-template-kwargs` | 1762, 2112 |
| Chat / reasoning (101) | `jinja`, `prefill-assistant`, `reasoning`, `reasoning-format`, `reasoning-effort`, `reasoning-preserve`, `reasoning-budget`, `reasoning-budget-message`, `n-predict` | 1960, 1964, 1967, 1968, 1975, 1985, 2002, 2005, 2010 |
| Vision (102) | `mmproj-offload`, `mmproj-device`, `image-min-tokens`, `image-max-tokens` | 1776, 1777, 1781, 1782 |
| Hardware (107, MoE left out) | `n-gpu-layers`, `n-cpu-ffn`, `op-offload`, `repack`, `no-host`, `lazy-mode`, `load-mode`, `fit`, `fit-ctx`, `fit-target`, `device-draft`, `n-gpu-layers-draft` | 1875, 2026, 2054, 2063, 2070, 2077, 2083, 2087, 2091, 2092, 1871, 1870 |
| Speculative decoding (112) | `spec-draft-n-max`, `spec-draft-p-min`, `spec-draft-n-min`, `spec-draft-n-ubatch`, `spec-draft-type-k`, `spec-draft-type-v`, `spec-ngram-mod-n-match`, `spec-ngram-mod-n-min`, `spec-ngram-mod-n-max`, `spec-ngram-simple-size-n`, `spec-ngram-simple-size-m`, `spec-ngram-map-k-size-n`, `spec-ngram-map-k-size-m`, `spec-ngram-map-k4v-size-n`, `spec-ngram-map-k4v-size-m`, `spec-ngram-map-k4v-min-hits` | 1799-1861 |

**Written by the configurator, not web-editable (10)**, each until the slice named: `model`,
`mmproj`, `model-draft`, `spec-type` (the Assets card, 2i); `n-cpu-moe`, `moe-cache-mib` (need the
model's facts, 2g, user U3); `device`, `split-mode`, `tensor-split` (GPU distribution, 2f);
`override-tensor` (tensor placement, 2j). A slice that enables one moves it from this list to the
table, in the same commit as its fe control.

**Where the list lives and how a test pins it.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **The two lists as constants in `pai-core` (`checks::WEB_PRESET_KEYS`, `checks::PRESET_KEYS_NOT_ON_WEB`), the bff reading the first; a `pai-app` test pins them against `render_section`** | Two constants moved from the bff to `pai-core`; one test in `pai-app`, which has both `render_section` and the full fixture | None found: the keys of `render_section(&full_preset())` (`presets.rs` 2774, a struct literal with every field set and no `..Default`, so a new field cannot be left out) read with `ini::parse_sections` must equal the union of the two lists, and the two must be disjoint. A name that is not a key, a key the configurator stops writing, and a new key nobody classified each fail it | **Chosen** |
| The list in the bff, pinned against a literal copy in its own test, plus `pai-core`'s tables (`PRESET_INT_KEYS` without `moe-cache-mib`, `PRESET_FLOAT_KEYS`, `PRESET_ENUM_KEYS` without `split-mode` must be in it) | No move | The literal copy is the list again; the bool, text and device keys (`embeddings`, `fit`, `jinja`, `no-host`, ...) are in no `pai-core` table, so a wrong name among them passes. This is how about 40 wrong names got into the first draft | Rejected |

`pai-bff` cannot link `pai-app` (its build script needs a llama.cpp clone), which is why the pin sits
in `pai-app`; the constants go in `checks.rs` beside the other preset key tables the manager uses.
The bff test keeps the slice-3 cases (`model`, `n-cpu-moe`, `foo` are 400). The fe side (each enabled
control sends its key) is pinned by the fe tests of each sub-slice, against the same 02e tables.

Why a list rather than the contract's key syntax: the manager does not check unknown keys
and llama-server refuses to start on one, so a syntax rule would let any web caller stop the next
start; the list fails closed, and it also answers the contract's open point on `model: null` (400,
never sent by the fe). A `[` at a value's start needs no rule: the value never starts a line. Then
each set value goes through `checks::comment_markers(key, value)`, for every key, not only the text
keys the manager checks, since `;` and `#` cut a value silently for every reader: 422 `comment-markers`
field the key.

**(c) The manager checks the edited section whole: confirmed** (`presets_file`, above). An untouched
hand-edited bad value in that section is refused too; other sections are not checked. The 422 is
`{key, args, field}`, `field` given by one rule per key, in one bff table beside the server file's:
`args[0]` for `not-whole-number-in-range`, `comment-markers`, `not-a-number`, `not-one-of`,
`not-json-object` and `min-above-max` (its minimum key); `fit-target` for `fit-target-format`;
`moe-cache-mib` for `moe-cache-with-tensor-split`; `load-on-startup` for both `load-on-startup-*`;
`model` for `preset-no-model`; `override-tensor` for both `override-no-*`; no `field` for
`invalid-preset-id` and `preset-name-taken`. A field the page does not show as an enabled control is
the fe's business (brief 02h, 143 and 144).

**(c1) An inline comment on an untouched line (defect found 2026-11-17 in 3eb24b2; decided the same
day).** `preset_section` runs `comment_markers` on the RAW value of each `PRESET_TEXT_KEYS` line
(`checks.rs` 639-646; `RawSection` keeps the comment in the raw value, 571-628), so an edited section
holding `model = a.gguf ; Q8` (or a comment on `mmproj`, `model-draft`, `override-tensor`,
`chat-template-kwargs`, `reasoning-budget-message`, `fit-target`) is refused 422 `comment-markers` at
every web save, though the bff leaves that line byte for byte and llama-server reads it cut at the
comment (`common/preset.cpp:201-202`). The same rule refuses **switching such a preset on**: the
section is new to `presets.ini`, `presets_file` gets only `presets.ini` as `old`
(`service.rs` `check_contents`), so it is checked whole, raw lines included; that hits the web switch
and any client that moves a section unchanged. The GUI's save is not hit because it rewrites the
section from parsed (cut) values. Every other rule of `preset_section` reads `s.get` (the value cut
at the comment) or the header, so this is the only raw-line rule; the server file's `server_file`
also checks raw lines but is not reached by a byte-for-byte edit (outside this design).

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. `comment_markers` only on a key line no current preset file holds identically in the section of the same id** | `preset_section` takes the known sections; `presets_file` gains the other file's text, as `presets_disabled_file` already has; one call in `check_contents` | A sender can get past the check only with a `(key, raw value)` pair a root/LocalSystem-owned file already holds in that very section: it cannot introduce a value with `;` or `#`. Any changed key, value or spelling is checked | **Chosen** |
| B. `comment_markers` on the cut value | One line | Never fires (the cut value has no marker), so a value the GUI or `pai` is about to write with `;` reaches the file and is silently shortened; the check is gone in all but name | Rejected |
| C. Drop the manager's check, trust the writers' own (`pai-app` `validate_for_save`, the bff's `parse_body`) | Removes code | The manager stops checking a rule for any caller; breaks "the manager does not trust the bff" | Rejected |

**The rule.** A key line of a section in the new text is exempt from `comment_markers` when a section
with the same id (exact, as the header is kept byte for byte by both the save and the switch) in
`old` or in the other preset file as it is now holds a key line with the same key and the same raw
value (both trimmed, as `raw_sections` stores them). Every other rule of the section still runs on
the whole section (decision c). Lines `set_key` removed while collapsing duplicates need nothing: a
removed line is not checked. Applies to `WriteFile` and `WriteFileIf` alike (both go through
`check_contents`) and to both files: `presets_file(new, old, other, models_max)` with `other` =
`presets.ini.disabled`, `presets_disabled_file(new, old, enabled)` with `old` and `enabled` as known.
The bff keeps its own `comment_markers` on each set value (a 422 before the manager); `pai-app`
keeps `validate_for_save`; the manager's check stays the one that holds for every caller.

**(d) The keys and `running`.** `presets-malformed` (400) and `preset-changed-elsewhere` (409) are
accepted, on the pattern of `server-malformed` and `server-changed-elsewhere`. `running` is true when
the section was written to `presets.ini` and any instance serving it is `active` or `activating`.
Which instances serve a preset: every instance of the engine whose file holds it, since each
instance's llama-server gets the engine's one `presets.ini` (`launch::server_args`, `--models-preset`)
and the manager already counts load-on-startup against every instance's `ModelsMax` for that reason.
With one engine today, that is every instance: `list_instances`, then `status` of each until one is
active or activating. A failed status read after a done write gives `running: true`, as for the server
file. When engines arrive (item 10) the list is filtered by the engine. Superseded by "Nodes and
instances" (f): `running` reads the instances the preset is in effect on.

**The bff's steps for a PUT**, each failure answered before the next: session (401); the body (400,
then the comment-marker 422); read `presets.ini` as the user (`ReadFileAs`) and find the section
(`id` matched in any letter case), else read `presets.ini.disabled`, else 404 `no-preset-named`; the
section revision compare (409); apply the edits in key order (below), `null` by `remove_key`, a string by
`set_key` with the value trimmed; a text equal to the one read is 200 with the current revision and no
write (so `{}` with a fresh revision is 200; a stale one is 409 first); else `WriteFileIfAs` with the
text read as `expected` (`Changed` is 409), the manager re-running its checks (422); then `running`;
200 `{revision of the section as written, running}`. The other answers, the write's own time limit
and 504 `client-timeout` are the server file's (slice 8), shared code. The id is only matched against
section headers; the two file names are fixed, so no path comes from the URL.

**As built and reviewed (2026-11-17, `crates/bff/src/presets.rs` `save`, `parse_body`, `apply`;
tests `crates/bff/tests/preset_save.rs`, `src/tests/preset_body.rs`).** The route follows the steps
above, the 422 field table (`field_of`) and `running` (decision d, the switch's `running`). Decided
during the build and accepted:

- A body whose `Content-Type` is not `application/json` (a charset parameter allowed) is 400
  `presets-malformed` before any connect: the server save's and the switch's `json_body` gate.
- A set value is trimmed of spaces and tabs only; one whose first or last character is another
  Unicode whitespace (U+00A0, U+2028, ...) is 400, because `pai_core::ini` reads a value with
  `str::trim` (Unicode `White_Space`) and would read back a shorter value than the one written.
  Such characters inside a value are allowed.
- After a landed write, a refusal or failure of the state read, or a limit that runs out on it,
  answers 200 `running: true`, as the switch does: the preset is saved, only the state is unknown.
  A refusal there does not end the session; the next call that needs the right does.
- A preset present in both files: the `presets.ini` copy is edited, the one GET and the list show.
- The total limit is `write_timeout` from the start of the request, its reads within `timeout`;
  the write starts only while the answer is still wanted (`WriteState::may_write`).

Two small corrections, neither blocking the commit, each one test and a few lines:

- **Edit order.** The design said "body order", which the build cannot keep: `values` is a
  `serde_json::Map`, insertion-ordered only with serde_json's `preserve_order` feature, which this
  workspace enables through `pai-app`'s dependencies and not for `pai-bff` built alone
  (`serde_json::Map` docs, docs.rs/serde_json: a `BTreeMap` unless `preserve_order` is on). Edits of different keys commute (each touches only its own
  lines), but two keys missing from the section are appended in map order, so the bytes written
  depend on how the binary was built. Decision: the bff applies the edits sorted by key, so new keys
  land in a fixed order a test can pin.
- **A save that changes nothing** answers 503 `client-unavailable` when the state read outlasts the
  limit (`TimedOut::Cancelled`, no write asked). Nothing needed writing, so it should answer as the
  landed case does: 200 with the revision and `running: true`.

**(e) Reloading llama-server after a save: later, not now.** The v1.0.0 router re-reads its preset
file at `GET /models?reload=1` (any non-empty value, `tools/server/server-models.cpp:2166-2169`) and
unloads each running model whose preset changed or was removed (`:947-965`); it also reloads by itself
at the next request after a download finishes (`need_reload`, `:1124-1128`, `:1498`). Calling it from
the bff is a new boundary: bff to llama-server over HTTP, with the instance's address and, when one is
set, its API key; and it unloads a model mid-conversation. It needs its own design and a user choice
(apply now or on restart), so today `running` drives "restart to apply". Note for the docs: a running
router can pick up a saved preset before a restart, at its next reload.

**(f) The configurator's "Saved preset [id]".** It omits that a running router keeps the old preset
(until a restart or the reload above). Recommended as a small plan item, not part of this design: under
the manager the GUI already reads the instance's state, so "saved, restart to apply" when the preset is
in `presets.ini` and the instance is active is one status read and one string.

**The switch on and off (item 11b).** Two files cannot be replaced atomically together. Options:

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **The bff makes two compare-and-swap writes, destination first, as `presets::move_between`** | No manager change: read both files, `WriteFileIfAs` the destination with the section added (`text::replace_section` of the raw `section_text`), then `WriteFileIfAs` the source without it | A failure or `Changed` between the two leaves the preset in both files: read as enabled (`load_listed`'s rule), and the next switch mends it (the destination's twin is replaced, the source's deleted) | **Chosen** |
| A manager `MovePreset(As)` doing both writes under `writing` | Two methods per face, protocol 3 | Still not crash-atomic: the same two-file state after a crash; gains only that no other manager write lands between the two, which the two compares already detect | Not now |

The manager's checks were made for this order: switching off adds the section unchanged to the
disabled file, where `presets_disabled_file` and `preset_ids_free` let a section `presets.ini` holds
unchanged through, so it is never refused; switching on adds a section new to `presets.ini`, checked
whole with the load-on-startup count, and `preset_ids_free` lets it through because the disabled file
holds it unchanged. The switch takes no revision (it moves the section unchanged). A missing disabled
file is created with the configurator's header text; `WriteFileIf` refuses a missing file
(`Changed`), so the first switch off uses `WriteFileAs` for that one file only when the read found
none (a race there is two creators of the same header, harmless). Answers: 200 `{enabled, running}`,
already there 200 with no write, 409 `preset-changed-elsewhere` on `Changed` with "reload the list"
(new for the contract), 422 as the save, 404, 401, 403, 503, 504. A per-bff lock is not needed: the
compares catch every interleaving, the losing tab gets 409.

**Trust boundaries.** As the server file's: browser to bff, the session and the same-origin guard;
bff to manager, the kernel's peer identity and the principal re-checked in `pai`. A `pai` member (or a
compromised bff) can write any listed key with any one-line value, which can stop the engine's next
start (a bad `fit`, a flag value llama-server refuses): the same power the GUI and `pai` give that
user, no more. Fails closed: a bad body, an unlisted key, a stale section, a changed file, any check;
nothing is written.

**Order.** After slice 8 (its route gives the shared error and time-limit code), item 11 (the list)
and item 11c (the read, with the section revision); 11d is independent.

**Slices**, each test first, in order:

1. **`ini::text::remove_key` and `set_key` (pai-core).** Done when: removing a key drops every line of
   it in the named section, in any letter case, and only there (the same key in another section, a
   comment naming it and `ctx-size-draft` stay), each other byte equal, LF and CRLF files alike; an
   absent key leaves the text equal; setting a key with three lines leaves one, at the first's place,
   with the new value, the parsers reading it; setting a new key appends it as `replace_key` does.
2. **The section revision (bff, in item 11c's read).** Done when: the same section read twice gives the
   same revision; a change in another section, or a section appended after it, does not change it; a
   change in the section does; the same text in the other file gives another; two routers give
   different ones.
3. **The body to the new text (bff, pure, no manager).** A function from the body and the file text to
   the text to write or a 400/422. Done when: `{}` gives the text unchanged; a set key replaces only
   its line (the file's other bytes equal, a comment above it kept); `null` removes every line of the
   key; an unlisted key (`model`, `n-cpu-moe`, `foo`) is 400; a value with LF, CR or another control
   character, an empty value, a number, a missing `revision` are 400; `a;b` is 422 `comment-markers`
   field the key; `CTX-SIZE` in the body is 400.
   - **3a. The key lists in `pai-core` (before 3's list test).** `checks::WEB_PRESET_KEYS` (the 65
     above) and `checks::PRESET_KEYS_NOT_ON_WEB` (the 10). Done when a `pai-app` test passes: the keys
     of `render_section(&full_preset())`, read with `ini::parse_sections`, equal the union of the two
     lists, and the lists share no key; renaming one entry of either list (say `min-p` to
     `min-markers`) makes it fail. The bff's check reads `WEB_PRESET_KEYS`; its own list goes.
   - **1b. `set_key`'s equal-value case only for the exact spelling (pai-core).** Done when: a section
     with `CTX-SIZE = 4096`, set to `ctx-size` `4096`, gives `ctx-size = 4096` at that line; `ctx-size
     = 4096 ; note` set to `4096` stays byte for byte, as today.
4. **The route `PUT /api/presets/{id}`.** Done when, against the fake manager: a fresh revision writes
   through `write_file_if` with the text read as `expected` and answers 200 with the revision the GET
   then returns; a stale revision, the section moved to the other file, and the manager's `Changed`
   are 409 with no write; an id in neither file 404; a switched-off preset is written to
   `presets.ini.disabled` and answers `running: false`; each refusal key maps to its `field` (table
   above, one test per rule); `running` true for an enabled preset with an instance active or
   activating, false when every one is inactive, true when the status read fails after the write; no
   session 401 with no connect; the same text 200 with no write.
5. **The switch `PUT /api/presets/{id}/enabled` (item 11b).** Done when: switching off writes the
   disabled file first, then `presets.ini`, the section's bytes equal in its new file; a missing
   disabled file is created with the header; a `Changed` on the second write leaves the preset in both
   files and answers 409, and a second switch mends it; switching on a load-on-startup preset past
   `ModelsMax` is 422 with nothing written; already there is 200 with no write.
6. **Untouched inline comments pass the manager (pai-core `checks.rs`, one call in the manager's
   `check_contents`; decision c1).** Done when, as `checks` unit tests: `presets_file` with `old`
   holding `[a]` `model = a.gguf ; Q8` and `ctx-size = 4096`, and `new` the same with `ctx-size = 8192`,
   is Ok; the same with the model line changed to `model = b.gguf ; Q8` is 422 `comment-markers`
   `model`; a line added to that section, `reasoning-budget-message = a;b`, is refused; the model line
   identical but held only by another section `[b]` of `old` is refused; a section new to
   `presets.ini` that `other` (the disabled file) holds with the comment line, its header equal, is Ok
   (the switch on); `presets_disabled_file` passes the comment line known from `old` and from
   `enabled`; a section new to both files with `model = a;b.gguf` is still refused. `check_contents`
   passes `presets.ini.disabled` as `other`. `pai-app`'s
   `save_validation_rejects_comment_markers_in_free_text_fields` and the bff's 422 `comment-markers`
   test stay green unchanged. In the same slice the `comment-markers` text in
   `crates/core/strings/en_US.toml` and `cli.toml` becomes `{0} contains ';' or '#', which starts a
   comment in the INI format and cuts the value short; use a value without those characters` (it was
   "use a path", wrong for `chat-template-kwargs` or `fit-target`).

Then the docs agent updates the contract (the section revision and its 409 wording, the key list
instead of the key syntax, `presets-malformed` for an empty value, the switch's 409),
`crates/bff/README.md` and `ini.rs`'s header (the two transforms and the duplicate rule).

**For the user to decide.** Nothing blocks the slices. Two choices are recommendations the user may
overrule: (1) the section revision rather than the file's (recommended); (2) reloading llama-server
after a save stays a later design (recommended), with "restart to apply" meanwhile.

### Nodes and instances (step 10 item 13)

Designed 2026-11-17, rewritten the same day for the user's requirement change (presets are a shared
pool per node, assigned to instances); built after the web UI's preset cards (2h.5 to 2h.10). Revised again the same evening for profiles: "Revision: profiles" at the end of this
record wins over (a) to (j).

**The user's decisions (2026-11-17).** The web UI's top level is the node (this machine under its host
name), its instances inside, each with a Server tab and a Presets tab, no top-level Models entry (an old
`#/models` link opens the `default` instance's Presets); more nodes later without redoing the page.
Each instance is collapsible and shows, collapsed, its engine, its port and its tags; tags are labels
only, the router routes by model name; the Overview (behind sign-in since a600a46) shows port and tags. Instances are
added and removed from the web UI, llama.cpp first, each on its own port; `default` cannot be removed;
a running instance is stopped before its removal. Strata is a step of its own. **Presets are a shared
pool per node, assigned to instances, many to many**: removing an instance removes only its
assignments, never a preset; editing a preset applies to every instance it is assigned to; one preset
on several instances is one model served several times, and the router picks a running instance.
Before a preset is applied on an instance, a resource check: that instance's `ModelsMax`, an estimate of
GPU memory against the instance's GPUs, the model file present on the node, the preset's keys accepted
by the instance's engine. On and off: a preset has a global switch, and an assignment may override it
explicitly per instance ("Entrambi, per assignment se vuoi esplicitamente fare override"). One node
now, without closing assignments to instances on other machines (R13, step 14). No migration code.

**What exists.** An instance is a file: a new `server@<id>.ini` in the engine's directory adds it
(`WriteFile`, `service.rs`; `paths::instance_ids`); the Linux template unit runs any id; on Windows
`Start` creates the missing `llama.cpp_<id>` service and the manager's start (`scm.rs` `sync`) deletes
services with no file. There is no remove. Every instance gets the engine's one `presets.ini`
(`launch::instance_command`, `--models-preset`), so `check_contents` counts `load-on-startup` against
the lowest `ModelsMax` of all instances; the switch moves a section between `presets.ini` and
`presets.ini.disabled`; the GUI and `pai` read and write those two files (`pai-app`
`server_control::ConfigFile`, the instance `default` only). Ports are unique already (`check_address`,
`AddressInUse`). An unset `StateDir` is one shared folder, where snapshots are named by the model's file
stem (`slot_save.rs`). `GET /api/instances` is `{id, engine, state}` from `ListInstances` and `Status`,
the manager's two unauthenticated calls; `server@<id>.ini` needs `control` to read, which the bff's
account lacks. The inputs of a memory estimate are in `pai-core` since slice 10a (1694064):
`gguf_shape` (`local_shape`, a pure-Rust header reader of a regular file, `kv_per_token`,
`GPU_RESERVE`, `MAX_HEADER`, `REF_CTX`) and `devices` (the `--list-devices` parser); the GUI's
placement estimate (`hf_fit::estimate`), the GPU pool (`hf_fit::gpu_pool`) and the probe itself
(`devices::list`) stay in `pai-app`, which the manager does not link.

**(a) The pool, the assignments, and what each instance is given.**

- **The pool is today's pair**, `presets.ini` (switched on) and `presets.ini.disabled` (switched off) in
  the engine's directory: the global switch stays exactly the switch that exists. Nothing moves.
- **The assignments** are a new file of the manager's, `assignments.ini` beside them: one section per
  instance id, one key per assigned preset id, the value `inherit` (follow the global switch), `on` or
  `off` (the explicit override). The key `*` assigns every preset of the pool, an explicit key winning
  over it. A preset id has only letters, digits, `.`, `-`, `_` (`checks::valid_preset_id`), so `*` is
  never one.
- **Each instance is given a file the manager renders**, `presets@<id>.ini`: the pool's `[*]` section,
  then every preset assigned to the instance and in effect on (override, else the global switch), each
  section copied byte for byte from the pool file that holds it, under a header saying it is generated.
  The launch passes it (`--models-preset presets@<id>.ini`). The manager renders under its `writing`
  lock after every write of a pool file, of an assignment, or of an instance's create or remove, and
  renders every instance again at its own start (as `sync` heals the Windows services), so a write that
  failed halfway is mended. No client writes it (`BadFileName`).

| Option for what an instance is given | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. The manager renders `presets@<id>.ini` at each write** | One render function in `pai-core`, called by the manager's writes and its start | Several files per write: pool first, then the renders; a failure in between is an `Io` reply and is mended at the next write or start | **Chosen**: the file is always current, so a later reload of llama-server (`?reload=1`) sees an edit without a restart |
| B. `run-instance` renders it at the instance's start | No render in the write path | The instance's account must own a writable place (`/etc` is not); errors appear only at start; a reload sees nothing new | Rejected |
| C. Each instance reads the pool directly | Nothing to render | llama-server offers every section it reads: no assignment possible | Rejected |

| Option for the assignments | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. One `assignments.ini` per node** | A file and a manager method to change it | The remove of an instance edits it under the lock | **Chosen**: assignment toggles move no server revision, and the node's whole map is one read |
| B. A `Presets` key in each `server@<id>.ini` | No new file | Every toggle moves the server revision (409s on an open Server tab); the whole-file saves must carry it | Rejected |
| C. A key in each pool section | No new file | The pool would no longer be a file llama-server can read (macOS reads it directly) | Rejected |

**Today's machines.** The packages ship `assignments.ini` holding `[default]` and `* = inherit`, copied
only when missing (the defaults' rule), so an upgrade or a fresh install serves on `default` exactly
what `presets.ini` serves today, and the GUI and `pai`, which know nothing of assignments, keep their
meaning: a preset they add or switch on is served by `default`. An administrator who wants `default`
to serve less replaces the `*` with explicit keys. No file is moved by hand; the "move by hand once" of
the earlier version of this record is void.

**(b) The checks.** The pool files keep their content rules (`presets_file`, `presets_disabled_file`,
`preset_ids_free`: ids unique across the pool) without `ModelsMax`, which moves to the instances. The
resource checks run on each instance's render: for every write, the manager renders the instances the
write touches and checks, in each render, only the sections that are new or changed against the
current render (the rule `presets_file` already has), so a preset already applied is never re-judged.
A refusal names the preset and the instance (`args` `[preset, instance]`) and writes nothing.

1. **`ModelsMax`**: the render's `load-on-startup` count against that instance's `ModelsMax`
   (`startup_count`, as today, per instance).
2. **Memory: the full-GPU estimate** (user, 2026-11-17: refuse anything over it, even with `fit` on or
   a CPU placement). The estimate is what the preset would take if every tensor llama.cpp can put on a
   GPU were there: the tensor bytes of the `model` file (every shard), less the input embedding tables
   (`token_embd`, `per_layer_token_embd`: llama.cpp keeps them in host memory whatever the placement),
   plus the KV cache for `ctx-size` tokens at `cache-type-k`/`-v` (f16 when absent); an absent or `0`
   `ctx-size` is the model's trained context (`<arch>.context_length` in the header), as llama.cpp
   reads `n_ctx = 0` (`common/common.h:471` in the v1.0.0 clone). The placement keys (`fit`,
   `n-gpu-layers`, `n-cpu-moe`, `cpu-moe`, `override-tensor`, `device`, `tensor-split`) do not lower it.
   Refused (`model-profile-over-memory`, `args` `[profile, instance, needed MiB, available MiB]`) when
   it exceeds the sum over the node's GPUs of total memory less `GPU_RESERVE` each. Read: the GGUF
   headers (`pai_core::gguf_shape::local_shape`: tensor sizes, input embeddings, KV per token) and the
   GPUs (total MiB per card from the engine's `llama-server --list-devices`, one card seen by two
   backends counted once, as `gpu_pool` does). Not counted: the multimodal projector, a draft model,
   compute buffers, and other instances on the same GPUs: every instance is checked alone against all
   the node's GPUs (user, 2026-11-17). Root opens the path a `pai` member wrote: a regular file only
   (no FIFO or device, `local_shape` since 10a), the read capped at `MAX_HEADER`; the reply gives the
   two sizes, nothing of the file's content.

   *Slice 10b's decisions (2026-11-19, architect; each a preference unless sourced):*
   - **Where and which delta**: the same two places as the model-file check (`set_model_profile`, and
     `check_contents` for `Models` and `ModelsDisabled`), after it, per instance in id order. A section
     of the new render is judged on its effective keys (its own, else the render's `[*]` ones: llama.cpp
     cascades the global section into every profile, `tools/server/server-models.cpp` 766-769 in
     v1.0.0). Refused when `needed > available` **and** `needed` is larger than the same profile's
     estimate in today's render (0 when it is not in effect today); `needed` is that one profile's
     estimate, never a sum over the render. So a save of an unrelated key, or a switch off, never fails
     on a profile that was already over (GPUs swapped, a hand edit), and any write that makes a profile
     larger is judged. Today's estimate is found by section id (as built, 2026-11-19): a byte-identical
     section estimates the same, so it is not growth, and no byte compare skips it (every section in
     effect has its header read at each pool write, capped at `MAX_HEADER`). A client can never write
     `[*]` (refused `invalid-model-profile-id`), so the cascade reaches the check only from a
     hand-edited `[*]` kept by a save; no client write grows a profile through `[*]`. The GPUs are
     asked only once a section has grown.
   - **The keys**: `model` (resolved as in 3), `ctx-size` (absent, `0` or not an integer: the trained
     context, else `REF_CTX` when the header has none), `cache-type-k`, `cache-type-v` (absent: `f16`;
     the content checks already refuse a value outside `KV_CACHE_TYPES`). The KV term is the f16 bytes
     per token of `kv_per_token` times the context times the mean of the two types' sizes relative to
     f16, per 32 elements f32 128, f16 and bf16 64, f8_e4m3 32, q8_0 34, q5_1 24, q5_0 22, q4_1 20,
     q4_0 and iq4_nl 18 (`ggml/src/ggml-common.h` block `static_assert`s, `ggml/src/ggml.c` type traits
     for f8_e4m3; exact when K and V share a type or a head size). A layout `kv_per_token` cannot read
     costs `FALLBACK_KV`. Only those long spellings are read (`c = ...` escapes the check; the
     configurator and the web UI write `ctx-size`).
   - **Not judged** (no refusal, no estimate): a profile with a fetch key (`FETCH_KEYS`, as 3), no
     `model`, or a `model` whose header cannot be read (missing, not GGUF, over `MAX_HEADER`): the
     launch fails as it does today, and 3 already refuses a missing file the write adds.
   - **The GPUs**: the manager runs the engine's `llama-server --list-devices` (the exe the launch uses,
     `paths::llama_server_exe`, found beside the manager's own root-owned binary or through
     `HKLM\Software\llama.cpp`) **as itself** (root, LocalSystem), not as the instance's account: totals
     are per card, not per account, and dropping to `private-ai` with its `render video` groups needs
     supplementary groups, which std's `CommandExt` has only on nightly (`groups`), or on Windows a
     virtual account's token. Killed after 30 s. Cached in the `Manager` for its life, keyed by the
     exe's path and modification time (an engine upgrade replaces the file; a GPU change takes a reboot,
     which restarts the manager); a failed probe is not cached. Probed only when a section is judged.
     As built (`pai_core::proc::run_hidden_probe_within`): no stdin; stdout and stderr drained by one
     thread each, keeping 4 MiB of each, so a chatty engine never blocks on a full pipe; at the bound
     the child is killed and reaped and its readers left detached; after a normal exit each stream is
     awaited for a 2 s grace and taken as empty past it (a helper of the child that inherited the pipe
     would otherwise hold the manager past the bound). The exe path is resolved once, at the manager's
     start (`ProbedGpus::for_node`): llama.cpp installed after the manager started is seen at its next
     start.
   - **No GPU, or no list** (spawn failed, timeout, no card with a size): the check is skipped. A
     CPU-only node would otherwise refuse every profile, and a broken probe would block every save,
     the fix of the engine included; the check guards the node's memory, not a permission (the writer
     already holds `configure`), so skipping widens nobody's rights.
   - In tests the GPU totals come from a seam on `Manager` (as `FileGroup`, `PasswordChecker`).
3. **The model file**: a `model` path must be a regular file on the node (each shard of a split one); a
   preset with `hf-repo` instead is not refused (the engine downloads it). Readability by the
   instance's account is not checked (a file in a 0700 home passes and fails at load, as today).
4. **The engine's keys**: the pool belongs to llama.cpp, so a llama.cpp instance accepts every pool
   key (llama-server checks its own keys at load). The rule is written as "the pool's engine is the
   instance's engine" and becomes a key list per engine when Strata shares a pool (its step).

Which writes run them: a new assignment or override in effect on; the global switch on (every instance
where the preset is assigned without `off`); a preset's save (every instance where it is in effect);
a `ModelsMax` lowered in a server save (that instance). A switch off, an assignment removed, a `*`
narrowed never fail a resource check. The model-file check refuses only a missing file the write ADDS: per instance, the
(profile, resolved path) pairs missing from the new render minus those already missing from today's
(slice 9, 2026-11-19). So a save of another profile, or of a key beside `model`, lands while a profile
in effect has lost its file outside the framework (the launch then fails as before); a decision, the
alternative (refuse every write while any render misses a file) blocking the fix of an unrelated key.
A save writes whichever pool file holds the profile, `models.ini.disabled` included (a profile there
is in effect where an `on` override assigns it), so both files' writes run the check.

**(c) Port and tags** (unchanged). The port stays `Port` in the instance's server profile, `server@<profile>.ini`, the profile its `instances.ini` section names (`ServerProfile`), never `server@<instance id>.ini`. Tags go in the same file,
`[Server] Tags = coding, fast`, a framework key never passed to llama-server, a `ServerConfig` field so
the GUI's and the web's whole-file saves keep them; 0 to 8, each 1 to 32 of `a-z`, `0-9`, `-`, no
duplicates, refused `server-bad-tags` (a preference). A `PUT .../server` body without `Tags` is 400
`server-malformed`, like any other key the read gives (as built in slice 12, replacing "absent keeps
the file's tags": the web UI is embedded in the bff, so no older page sends a body without it, and a
refusal cannot erase tags); `[]` clears them. The Overview gets them, with the port, through
a new unauthenticated call **`Instances() -> [{id, engine, port, profile_tags, instance_tags}]`** (D-Bus
`a(ssqasas)`, pipe `Instances`; (d')), the configured port of that profile (a running instance may use the
previous one until a restart), port 0 and no profile tags when the profile file is missing.

**(d) Manager protocol 3**, each guarded method with its `As` form, under `configure` and the `writing`
lock, recorded like every write:

- `Instances()`, above.
- `SetAssignment(instance, preset, value)`, `value` one of `none` (unassign), `inherit`, `on`, `off`;
  the key `*` takes `none` or `inherit`. Refuses `NoInstance`, a preset id the pool does not hold
  (`no-preset-named`, except `*`), and the resource checks; then rewrites the instance's section and
  its render. `assignments.ini` is readable through `ReadFile` like the pool files, never written by
  `WriteFile`.
- `CreateInstance(engine, id, port, tags)`: `engine` must be `llama.cpp` (`unknown-engine`; the
  argument now, so Strata adds no method); `valid_instance_id`, unique across the engines' directories
  (one today); `InstanceExists` when `server@<id>.ini` exists; the port through `checks::server_file`
  and `check_address`, which also refuses the bff's own listen port (`[Bff] Listen` in `bff.ini`,
  `AddressInUse` with `private-ai-bff`). Writes `server@<id>.ini` = `render_for(ServerConfig { port,
  tags, ..Default }, true)` and an empty render; boot start off; starts nothing. A new instance is
  assigned nothing; the administrator assigns presets from the pool on its Presets tab.
  UL1b supersedes it: "Amendment: generated ids, instances named by label or engine:port" (below)
  makes `CreateInstance(engine, instanceProfile, label, hostname, port)` name no id and answer the
  drawn id beside the port.
- `RemoveInstance(id)`: `NoInstance`; `InstanceProtected` for `default`; `InstanceRunning` unless
  `inactive` or `failed`. Then `ServiceControl::remove` (Linux `DisableUnitFiles`; Windows
  `DeleteService`, whose service may stay marked for deletion until its handles close, so a create of
  the same id meanwhile is a service error:
  [DeleteService](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-deleteservice),
  remarks), its section of `assignments.ini`, its render, and `server@<id>.ini` last, so a failure
  halfway leaves an instance that lists and can be removed again. Presets, models, snapshots and the
  Windows log stay.
- `Start` and `Restart` refuse `NoPresets` before any stop when the render has no section but `[*]`
  (`launch::has_presets_in` changes the same way).

Trust: the methods cross the boundary every write crosses (the bus or the pipe, the caller identified
by the OS, `configure` from polkit or the token, or the bff vouching for a current `pai` member). A
compromised bff can, during a member's session, assign and unassign presets and create and remove
stopped instances other than `default`, as it can already rewrite the files. Every refusal writes
nothing.

**(e) Snapshots per instance** (unchanged). An unset `StateDir` becomes `instance_state_dir()/<id>`
(as built in slice 11, the launch passes `instance_state_dir().join(id)` to `with_instance_defaults`).
`default` included, on every OS (coordinator, 2026-11-20: pre-release, no migration of the old root
folder), so Linux's shipped `crates/core/defaults/server@default.ini` must stop setting `StateDir` to
the root (open at the slice 11/12 review: its line 8 still does), like Windows'
(`crates/core/defaults/windows/server@default.ini`), which sets neither folder; every reader follows
(as built): the client restore
(`pai-app` `slot_state::restore_newest_with`, `effective_state_dir` given the root), the GUI and CLI
hints and the bff server document's `defaults.StateDir` (`crates/bff/src/server.rs` 95). The instance's
cwd and the model-file and memory checks keep the root (`instance_current_dir`).

**(f) The bff.** Every node-scoped route sits under the node's prefix `api` (`GET /api/node`, behind a session like every read since a600a46:
`{"name": <host name>, "api": "/api"}`, plus `version` and `engines` since slice 13 (after (g')); hub mode answers `GET /api/nodes` with the same objects and
`api` = `/api/nodes/<node>`): `instances` and everything below it, `presets` and everything below it,
`engines`. At `/api` in every mode: `version`, `session`, `node`, `nodes`.

- `GET /api/instances` items `{id, engine, state, port, tags, removable}` (as built in slice 12, without
  `removable`: (f')). The handler asks `ListInstances` (the ids, in the manager's order), `Instances`
  (port and both tag lists; a failure of that call, an older manager's, leaves port 0 and no tags) and
  `Status` per id (the state, which `Instances` does not carry); a `NoInstance` status drops that item,
  any other failed status read, an unreachable manager or a refusal fails the list (as built since
  step 10; the earlier "sorted by id, state `unknown`" was never built).
- `POST /api/instances` and `DELETE /api/instances/{id}`, as in (i) below.
- **The pool stays at `/api/presets`**: the list, `GET`/`PUT /api/presets/{preset}` (the save applies to
  every instance it is in effect on) and `PUT /api/presets/{preset}/enabled` (the global switch), same
  bodies, revisions and errors; a resource refusal is 422 with `args` `[preset, instance]`; `running`
  is true when an instance the preset is in effect on is `active` or `activating`. The list rows gain
  `assignments` ((j) 5).
- **An instance's Presets tab** (its exact shape in (j)): `GET /api/instances/{id}/presets`, the pool
  rows with this instance's `value` (`none`, `inherit`, `on`, `off`) and `effective` (served by this instance after its next
  start); `PUT /api/instances/{id}/presets/{preset}` body `{"value": ...}`, 200 `{effective, running}`,
  the resource refusals 422, 404 `no-preset-named`, 404 `client-no-instance`.
- New keys: `client-instance-exists`, `client-instance-running`, `client-instance-protected`,
  `client-no-presets` (409 each), `server-bad-tags`, `preset-over-memory`, `preset-model-missing`,
  `preset-engine-mismatch` (422 each), `instance-bad-id`, `instance-malformed`.

The contract (`fe/briefs/api-contract.md`) is the web UI session's; the coordinator hands it this part.

**(g) GUI, CLI, Windows.** `pai-config` and `pai` keep the pool files as they read and write them today
(`presets.ini`, `presets.ini.disabled`), and through the shipped `* = inherit` their presets reach
`default`; showing or changing assignments, and choosing an instance, wait until asked. Their saves now
also meet the resource checks (refusals in their strings, as every manager check). macOS (`Direct`):
unchanged, llama-server reads the per-user `presets.ini`. Windows: the same files in
`%ProgramData%\llama.cpp\config\` (created by the manager, they inherit the folder's ACL),
`DeleteService` behind `ServiceControl::remove`, `GlobalMemoryStatusEx`; type-checked only.

**(h) The router and other nodes.** The router sends a request for model `m` to a running instance of
the node whose render serves `[m]`. Other nodes: an assignment always names a preset of its own node's
pool and is checked by that node's manager, where the GPUs and files are; assigning a preset to an
instance on another machine is, with the director, writing the preset into that node's pool (an
ordinary preset write there) and assigning it there. Keeping one preset equal across pools is step 14's
to design; nothing here assumes one node.

**(i) Answers to the web UI's open points** (`fe/briefs/api-contract.md`, "Planned: nodes and
instances", numbered as there):

- Rules: an instance id is 1 to 32 of `a-z`, `0-9`, `-`, not starting with `-`; a port 1 to 65535 (the
  server save's rule, one rule for create and save); tags as in (c), JSON arrays of strings on the wire.
- (1) `POST /api/instances` `{"engine": string, "id": string, "port": number, "tags": [string]}`,
  `tags` optional. 400 `instance-malformed`; 422 `{key, args, field}`, `field` the body's name:
  `instance-bad-id` (`id`), `unknown-engine` (`engine`), `not-whole-number-in-range` (`port`),
  `client-address-in-use` (`port`, `args` `[id]` or `["private-ai-bff"]`), `server-bad-tags` (`tags`);
  409 `client-instance-exists`. The rest as every write: 401, 403, 413, 503 before asking, 504
  `client-timeout` once asked, `WRITE_TIMEOUT` (15 s).
- (2) `DELETE`: the same rules; 504 `client-timeout` when the outcome is unknown; 404
  `client-no-instance`; 409 `client-instance-running`, `client-instance-protected`.
- (3) `removable` on each list item, false for `default`, whose name is one `pai-core` constant.
- (4) Tags kept when absent from a server save, as in (c).
- (5) A never-started instance is `inactive` on both OSes (Windows: `status_failure` reads a missing
  service as `Inactive`).
- (6) `client-no-presets` on `start` and `restart`, before the stop: the render has no section but
  `[*]`. Switched-off presets are not in the render.
- (7) An `/api/instances/{id}/...` route for a missing instance is 404 `client-no-instance`; a pool
  route for a missing preset 404 `no-preset-named`.
- (8) Sorted by id; one failed status is `unknown`.
- (9) As in (f).
- (10) Below 1024 not refused (Windows has no privileged ports; on Linux the instance fails at start);
  a port another program holds (Strata on 8580) shows at `start` as `failed`: a probe at create is racy.
- (11) Answered by the pool: a new instance gets presets by assignment.

**(j) Answers to the web UI's second round** (`fe/briefs/api-contract.md`, "Planned: nodes and
instances", open points numbered as there; the architect, 2026-11-17). They refine (f):

1. Accepted: `GET /api/instances/{id}/presets` answers `{"all": "inherit" | "none", "presets": [rows]}`;
   a row's `value` is the explicit key only (`none` when only `*` covers it) and `"viaAll": <bool>`;
   `PUT /api/instances/{id}/presets-all` `{"value": "inherit" | "none"}` sets `*` (the manager's
   `SetAssignment` with preset `*`).
2. Accepted: the pool row's fields plus `value`, `viaAll`, `effective`, in the pool's order
   (`presets.ini` in file order, then `presets.ini.disabled`, an id in both listed once as on); an
   administrator's session, moving the idle deadline as the pool list; the pool list's errors plus 404
   `client-no-instance`.
3. `off` has no other use than excluding one preset from `*`; `none` and `off` serve the same without
   `*`. So the fe's three options per row are right (with `all` `inherit`: inherit, on, off; with
   `none`: not assigned, inherit, on). The manager still accepts `off` in either state (no special
   case), and narrowing `*` leaves explicit `off` keys, which serve nothing.
4. Confirmed: with the global switch off, `inherit` is `effective` false and `on` true.
5. Accepted: pool rows' `assignments` are `[{instance, value, viaAll, effective}]`, sorted by instance
   id, listing every instance with an explicit key or covered by `*`; an instance with neither is not
   listed.
6. Accepted: the 200 of the preset save and of the switch gain `"restart": [ids]`, the instances where
   the preset is in effect before or after the write and that are `active` or `activating`, sorted;
   `running` is true when `restart` is not empty, or when a state could not be read (then `restart` is
   `[]`). The assignment PUT's `running` is true only when that instance is running and its render
   changed (the preset's `effective` differs before and after). The bff derives both from the
   assignments and the pool it read before the write and the states after: no protocol change.
7. Confirmed: the assignment PUT has no revision and never answers 409; the last write of one
   (instance, preset) value wins, and the 200 carries the fresh `effective` whatever another tab
   switched. It can still be 422 (a resource check) or 404.
8. `preset-over-memory` `args` `[preset, instance, needed, available]`, the sizes whole MiB in decimal
   digits (needed rounded up, available down); no `field`. The manager checks the instances in id
   order and answers the first refusal, as every check answers one; nothing is written.
9. Wanted later, not for the first slices: the instance's Presets reply gains `availableMiB` and each
   row `needMiB` (the same estimate, the headers read per row and cached by path, size and mtime): slice
   14 below.
10. `preset-model-missing` `args` `[preset, instance, path]` (the first missing file, a shard
    included), `field` `model` on a save; `preset-engine-mismatch` `[preset, instance, engine]` (the
    instance's engine), no `field`.
11. Accepted: `load-on-startup-over-max` `[count, max, instance]`, `load-on-startup-unlimited`
    `[count, instance]`, the instance appended last. The GUI's and `pai`'s texts keep working:
    `strings::fill` substitutes `{n}` by position and ignores an argument no text names
    (`crates/core/src/strings.rs` `substitute`).
12. `client-no-presets` `args` `[instance]`, as `client-instance-exists` names its id.

**Slices 1 to 3** (built 2026-11-17 under the old names):

1. **The render** (`pai-core`, pure): pool texts plus an instance's assignment section give
   `presets@<id>.ini`. Done when: `*`, explicit keys over `*`, overrides over the global switch,
   `[*]` always first, sections byte for byte, an assigned id missing from the pool rendering nothing.
2. **The manager renders and launches.** `assignments.ini` (read, never `WriteFile`), the render after
   every pool write and at start, `instance_command` on `presets@<id>.ini`, `has_presets_in` without
   `[*]`, `ModelsMax` per instance on the render. Done when: two instances with different assignments
   and `ModelsMax` get different renders, a pool write over one instance's `ModelsMax` is refused naming
   it, a client write of `presets@a.ini` is `BadFileName`.
3. **Packaging**: the shipped `assignments.ini` (`[default]`, `* = inherit`) in deb, rpm and MSI, copied
   when missing. Done when: `xtask`'s package-content tests name it.

**Revision: profiles (2026-11-17, step 10 item 13a).** The user's decisions of the same evening replace
parts of this record; where (a) to (j) above and this block disagree, this block wins, and the words
"preset" and "presets" above read as "model profile". Slices 1 to 3 (the render, the manager renders
and launches, `assignments.ini` shipped) are built under the old names; the slice list below replaces
the old slices 4 to 14.

*The decisions (user, 2026-11-17).* (1) "Preset" becomes "profile" everywhere: code, API routes, error
keys, CLI, strings, docs and files, with no migration (pre-release: the installed files are renamed by
hand); llama.cpp's own words (`--models-preset`, its `docs/preset.md`), the benchmark specs and
bench.db's recorded data stay. (2) The node's menu has "Profiles" with two children, "Server" and
"Model": two shared pools; an instance is given ONE server profile and N model profiles, and the
instance page only makes those associations. (3) The server profile holds the port and the tags, so
a server profile serves one instance at a time. (4) Both kinds are per engine (llama.cpp now, Strata
in 13c, whose own override files Strata also calls "profiles"). So `server@<id>.ini` stops being an
instance's own file.

*Names.* The table every slice and the web UI session work from:

| Old | New | Where |
| --- | --- | --- |
| preset (concept, displayed) | **model profile**; plural "model profiles" | everywhere; displayed in sentence case: "Model profile", "Model profiles" |
| the instance's server settings | **server profile**; "Server profile", "Server profiles" | everywhere |
| `presets.ini` | `models.ini` | engine dir (`/etc/llama.cpp`, `%ProgramData%\llama.cpp\config`); per user on macOS |
| `presets.ini.disabled` | `models.ini.disabled` | the same |
| `presets@<id>.ini` (render) | `models@<id>.ini` | engine dir, the manager's only |
| `server@<id>.ini` (the instance) | `server@<profile>.ini` (a server profile; same format, `[Server]`) | engine dir |
| (none) | `instances.ini` (what an instance is, below) | engine dir, the manager's only |
| `assignments.ini` | unchanged (model profiles per instance) | engine dir |
| Rust: `Preset*`, `preset_*`, `ConfigFile::Presets`, `PresetsDisabled`, `Instance(id)` | `ModelProfile*`, `model_profile_*`, `ConfigFile::Models`, `ModelsDisabled`, `ServerProfile(id)` | every crate |
| `ManagerError::NoPresets`, `LaunchError::NoPresets` | `NoModelProfiles` | manager, core |
| `pai preset <verb>` | `pai model-profile <verb>` (same verbs); `pai server show/set/boot` unchanged, acting on the server profile of `default` | CLI |
| strings keys `preset-*`, `presets-*` | `model-profile-*`, `model-profiles-*` (mechanical: `preset` -> `model-profile`) | `en_US.toml`, `cli.toml` |
| GUI tab "Presets", "Server" | "Model profiles", "Server profile" | GUI |

Never a bare "profile" in code names, routes or keys: always `server`/`model` with it, so Strata's
override files (13c) keep their own name, "Strata runtime profile" (`strata_runtime_profile` in
code), and never collide.

*(a') What an instance is now.* Options:

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. `instances.ini` per engine dir**: one section per instance, `[<id>]`, key `ServerProfile = <profile>` | one file the manager owns, read like `assignments.ini` | create and remove write two files (instances, then the render; remove the reverse), mended at the next write or start as today | **Chosen**: the engine is the directory that holds the record, as for both pools; the engine package ships its own `default` (no framework coupling to llama.cpp, item 11) |
| B. A reserved key in `assignments.ini` (`@server = big`) | no new file | a key namespace shared with model profile ids; the file stops meaning one thing | Rejected |
| C. `Instance = <id>` inside the server profile | no new file | the instance's record spread over profiles; a switch writes two profiles and moves both revisions (409 on open pages) | Rejected |
| D. One node file `/etc/private-ai/instances.ini` with `Engine =` | ids unique by construction | the framework package would ship llama.cpp's `default` | Rejected |

An instance is its section in its engine's `instances.ini`: id (the section), engine (the directory),
server profile (`ServerProfile`), model profiles (its section of `assignments.ini`). `paths::instance_ids`
reads `instances.ini` (valid ids only) instead of listing `server@*.ini`; the Windows `scm.rs` `sync`
follows it, and only from a record that reads and names at least one instance: `sync` deletes services,
so a missing, unreadable or empty `instances.ini` skips it and is logged, never read as "no instances"
(fails closed; `default` is never removed, so a healthy record always names one). Ids stay unique across
engines (the manager reads every engine's file; one today). Clients read `instances.ini` with `ReadFile` (as `assignments.ini`) and never write it (`BadFileName`).

*The server-profile pool.* Options: **one file per profile, `server@<profile>.ini`** (today's file,
format, `render_for`, whole-file revision, server checks and the bff's server document, unchanged: the
id simply becomes the profile's name; profile names follow `valid_instance_id`, a safe file name), or
one `servers.ini` with a section per profile (section-scoped revisions and saves to build, as for model
profiles, for nothing gained). **Chosen: one file per profile.** Unused profiles are allowed and serve
nothing.

*The launch* reads the instance's section, then `server@<ServerProfile>.ini` directly (no render: the
manager owns no copy that could drift), and `models@<id>.ini`. Unset `StateDir` becomes
`instance_state_dir()/<id>` (by instance, (e)) in slice 11, together with what names the old folder;
until then it stays `instance_state_dir()`. `LaunchError::NoConfig` names the missing profile file, or
`instances.ini` when the instance cannot name a valid profile (no file, section or key, an empty or
invalid value): the launch never falls back to `server@<id>.ini`. A profile changed or switched while the instance runs applies at its next start (`running` in replies).

*(b') The checks* (each refusal writes nothing):

1. **Port**: unique among the profiles **in use** by instances (every engine) and against `[Bff] Listen`;
   two unused profiles may share a port (alternatives for one instance). `check_address` iterates
   instances and their profiles instead of `server@*.ini`. Run at a save of a profile in use, at
   `SetServerProfile` and at `CreateInstance`; an unused profile may hold any address until then. The
   manager reads `bff.ini` through `pai-core` `bff_cfg`, the service's own parse: no file is the default
   address; an unreadable file or an invalid `Listen` holds no address, since the service does not start
   on it. Refusal `AddressInUse(<other instance>)`, key `client-address-in-use` `[instance]`
   or `["private-ai-bff"]`, unchanged.
2. **One instance per profile**: `SetServerProfile` and `CreateInstance` refuse a profile another
   instance uses: `ServerProfileInUse(profile, instance)`, `client-server-profile-in-use`
   `[profile, instance]`, 409.
3. **`ModelsMax`** is the profile's; the per-instance `load-on-startup` check reads the profile the
   instance uses: at a profile save (the instance using it, none when unused), at `SetServerProfile`
   (the new profile against the instance's render), at a model-profile write or assignment (as before).
4. **Engine**: structural. A server or model profile is the engine's file, and the manager looks a name
   up only in the instance's engine directory, so another engine's profile is simply not found
   (`client-no-server-profile`, `no-model-profile-named`). Check 4 of (b) and the key
   `preset-engine-mismatch` are dropped.
5. Model-file and memory checks ((b) 2, 3) unchanged, under the new names.

*(d') Manager protocol 3* (3 ships with the first new method, `SetModelProfile`; the other methods of this
table join 3 while no release carries it, and a method added after a release that shipped 3 raises the
number). Every guarded method has its `As` form, needs `configure`, runs under the `writing` lock and is
recorded:

| Method (pipe name = D-Bus name) | D-Bus signature | Refusals |
| --- | --- | --- |
| `Instances()`, no authorization | `-> a(ssqasas)`: `(id, engine, port, profile_tags, instance_tags)`, the state left to `Status`; pipe objects `{id, engine, port, profile_tags, instance_tags}` (slice 12, 2026-11-20; `server_profile` joins after `engine`, `a(sssqasas)`, in slice 13, while no release carries 3) | none; port 0 and no profile tags when the profile file is missing |
| `ServerProfiles()`, no authorization (slice 14) | `-> a(ssqass)`: `(id, engine, port, tags, instance)`, `instance` `""` when unused; pipe objects of the same fields | none; port 0 and no tags when the file cannot be read |
| `SetInstanceTags(instance, tags)` | `(sas)` | `NoInstance`, `server-bad-tags` (the rule of (c), one key for both lists: decision 2026-11-20 below); writes `Tags = ...` in the instance's `instances.ini` section, `[]` writes the key empty (as built; read as no tags) |
| `SetModelProfile(instance, profile, value)` (slice 4's `SetAssignment`, renamed) | `(sss)` | `NoInstance`, `no-model-profile-named` (exact id; not for `*`), `model-profile-bad-value` `[value]` (none/inherit/on/off; `*` takes none/inherit), `Io` when a file it reads cannot be read (only an absent file is empty), checks 1 and 3 of (b), model file and memory once built. `ModelsMax` is judged only when the call raises the instance's `load-on-startup` count, and not when its server profile cannot be read. Renders every instance, as every other write does |
| `SetServerProfile(instance, profile)` | `(ss)` | `NoInstance`, `NoServerProfile`, `ServerProfileInUse`, `AddressInUse`, `UnresolvableHost`, `load-on-startup-over-max` (the new cap against the instance's render, even when the count does not rise), `Io` when a file it reads cannot be read. The profile the instance already names answers Ok and writes nothing. Never restarts the instance: the switch applies at its next start, and until then the old address stays bound while the checks judge the new one, so another instance given the old address fails at its start, not at the save |
| `CreateServerProfile(engine, profile, port)` (port `0` = absent, answer 2 below) | `(ssq)` | `unknown-engine`, `server-profile-bad-id`, `ServerProfileExists`; writes `render_for(ServerConfig { port, ..Default }, true)` (a create-if-absent under the lock, so it never overwrites) |
| `DeleteServerProfile(engine, profile)` | `(ss)` | `NoServerProfile`, `ServerProfileInUse` |
| `CreateInstance(engine, id, serverProfile)` (replaces `(engine, id, port, tags)`: port and tags are the profile's) | `(sss)` | `unknown-engine`, `instance-bad-id`, `instance-exists` (keyed refusals, slice 16), `NoServerProfile`, `ServerProfileInUse`, `AddressInUse`; writes an empty render, then its `instances.ini` section last (slice 16); assigned no model profile; boot off |
| `RemoveInstance(id)` | `(s)` | as (d), the refusals keyed `instance-protected`, `instance-running` (slice 16); removes the service, the `assignments.ini` section, the render, then the `instances.ini` section last; the server profile stays in the pool |
| `ReadFile`/`WriteFile`/`WriteFileIf` | unchanged | names: `server@<profile>.ini` (needs `control` to read, as today), `models.ini`, `models.ini.disabled`; `instances.ini` and `assignments.ini` read only; `models@<id>.ini` `BadFileName` |

UL1b supersedes the `CreateInstance` row above: "Amendment: generated ids, instances named by label or
engine:port" (below) makes `CreateInstance(engine, instanceProfile, label, hostname, port)` name no id
and answer the drawn id beside the port.

New `ManagerError`s: `NoServerProfile(profile)`, `ServerProfileInUse(profile, instance)`,
`ServerProfileExists(profile)`; `NoPresets` becomes `NoModelProfiles`. Trust: unchanged from (d); a
compromised bff can, during a member's session, also swap an instance's server profile (its port and
bind address) and create or delete unused profiles, as it can already rewrite those files.

*(f') The bff.* The routes, every one behind an administrator's session (`GET /api/instances` too, since a600a46):

| Route | Body / reply | Errors |
| --- | --- | --- |
| `GET /api/profiles/model` (was `/api/presets`) | `[{id, engine, engineAvailable, enabled, model, assignments}]` | as the old list |
| `GET`/`PUT /api/profiles/model/{id}` (was `/api/presets/{id}`) | unchanged bodies, `revision`, `restart`, `running` | `no-model-profile-named` 404, `model-profile-changed-elsewhere` 409, check keys 422 |
| `PUT /api/profiles/model/{id}/enabled` | unchanged | as the old switch |
| `GET /api/profiles/model/{id}/estimate` (later, slice 17) | as (j) 9 | |
| `GET /api/profiles/server` | `[{id, engine, port, tags, instance}]`, `instance` the id using it or `null`, sorted by id | 401, 503, 502 `client-other` (slice 14: read as the bff's own account, so no 403) |
| `GET`/`PUT /api/profiles/server/{id}` (was `/api/instances/{id}/server`) | today's server document and save, unchanged (`values`, `revision`, `defaults`, `limits`, `interfaces`, `withheld`; 200 `{revision, running}`, `running` for the instance using it) | `client-no-server-profile` 404 `[id]`, `server-changed-elsewhere` 409, `server-malformed` 400, check keys 422 |
| `POST /api/profiles/server` `{"engine", "id", "port"?}` | 201 `{id}` | `server-profile-bad-id` 422 `field` `id`, `unknown-engine` 422, `client-server-profile-exists` 409 `[id]` |
| `DELETE /api/profiles/server/{id}` | 204 | 404 `client-no-server-profile`, 409 `client-server-profile-in-use` `[id, instance]` |
| `GET /api/instances` | items `{id, engine, state, port, tags, instanceTags}` (slice 12), `boot` (slice 13); `serverProfile` and `removable` join with the slices that switch a server profile and create or remove instances: `tags` is what is shown (the profile's tags first, then the instance's, duplicates dropped, first kept), `instanceTags` the instance's own for editing (never the union: saving it back must not copy the profile's tags into the instance) | as (f) |
| `PUT /api/instances/{id}/tags` `{"tags": [string]}` | 204 | 404 `client-no-instance`, 422 `server-bad-tags` `field` `tags`, 400 `tags-malformed` |
| `PUT /api/instances/{id}/profiles/server` `{"serverProfile": <profile>}` | 200 `{running}` (true when the instance runs: restart to apply) | 404 `client-no-instance`, 404 `client-no-server-profile`, 409 `client-server-profile-in-use`, 422 `client-address-in-use`, `client-unresolvable-host` and `load-on-startup-over-max` (`field` `serverProfile` each) |
| `GET /api/instances/{id}/profiles/model` (was `.../presets`) | `{"all": "inherit" \| "none", "profiles": [rows]}` (field `presets` renamed `profiles`; rows as (j) 2) | as (j) 2 |
| `PUT /api/instances/{id}/profiles/model/{profile}` | `{"value"}` -> 200 `{effective, running}` | as (f), keys renamed |
| `PUT /api/instances/{id}/profiles/model` `{"all": "inherit" \| "none"}` (was `.../presets-all`) | 200 `{running}` | 404 `client-no-instance` |
| `POST /api/instances` `{"engine", "id", "serverProfile"}` (port and tags gone: the profile's) | 201 | (i) 1, minus the port and tag fields, plus 404 `client-no-server-profile` (`field` `serverProfile`), 409 `client-server-profile-in-use`, 422 `client-address-in-use` |
| `DELETE /api/instances/{id}` | unchanged | unchanged |

Renamed error keys (args unchanged unless said): `preset-name-taken` -> `model-profile-name-taken`;
`preset-no-model` -> `model-profile-no-model`; `invalid-preset-id` -> `invalid-model-profile-id`;
`no-preset-named` -> `no-model-profile-named`; `preset-changed-elsewhere` ->
`model-profile-changed-elsewhere`; `presets-malformed` -> `model-profiles-malformed`;
`preset-over-memory` -> `model-profile-over-memory` `[profile, instance, needed, available]`;
`preset-model-missing` -> `model-profile-model-missing` `[profile, instance, path]`;
`client-no-presets` -> `client-no-model-profiles` `[instance]`; `preset-engine-mismatch` dropped.
New: `client-no-server-profile` `[id]`, `client-server-profile-in-use` `[profile, instance]`,
`client-server-profile-exists` `[id]`, `server-profile-bad-id` `[id]`. Kept: every `server-*` key
(`server-malformed`, `server-changed-elsewhere`, `server-bad-tags`), `load-on-startup-*` (instance
last), `client-address-in-use`, `client-instance-*`, `instance-*`, `unknown-engine`. The tags rule of
(c) is unchanged, its key on the server profile.

*Answers to the web UI session (2026-11-17), refining the table above:*

1. Yes: the document of `GET /api/profiles/server/{id}` carries `"instance": <id> | null` (the instance
   using the profile, read from `instances.ini`), and the 200 of its `PUT` is
   `{revision, running, instance}`. Delete is offered only while `instance` is `null`; the manager still
   refuses a delete in use (409 `client-server-profile-in-use`), since the page may be stale.
2. `POST /api/profiles/server` takes an optional `"port"` (1 to 65535, the server save's rule, 422
   `not-whole-number-in-range` `field` `port`): `{"engine", "id", "port"?}`. The manager method is
   `CreateServerProfile(engine, profile, port)`, D-Bus `(ssq)`, `0` meaning absent (the file then has
   no `Port`, the default). No collision check at create: an unused profile serves nothing; the check
   runs when it is put in use. Create-then-edit stays possible for every other key.
3. The body of `PUT /api/instances/{id}/profiles/server` is `{"serverProfile": <profile>}`. On that
   route `client-address-in-use` and `load-on-startup-over-max` carry `"field": "serverProfile"` (the
   choice that causes them), as do `client-no-server-profile` and `client-server-profile-in-use` on
   `POST /api/instances`.
4. Confirmed: `no-preset-named` -> `no-model-profile-named`, `preset-changed-elsewhere` ->
   `model-profile-changed-elsewhere`, `preset-no-model` -> `model-profile-no-model`,
   `invalid-preset-id` -> `invalid-model-profile-id`, `preset-name-taken` -> `model-profile-name-taken`,
   `presets-malformed` -> `model-profiles-malformed`. `client-no-instance` stays on every
   `/api/instances/{id}/...` route for a missing instance; `client-no-server-profile` `[id]` is a new
   key, answered on the `/api/profiles/server/{id}` routes and wherever a body names a missing server
   profile (it does not replace `client-no-instance`).
5. (Grep safety.) The existing strings keys `profiler-attach*` (and the fe's `server-profiler-attach*`)
   share the letters `server-profile`; every new key has a hyphen right after `profile`
   (`server-profile-bad-id`, `client-server-profile-*`), which `profiler` never has, so grep for
   `server-profile-` (with the hyphen) or `-w`, never the bare `server-profile`.

*User decisions, second round (2026-11-17):*

- (a) The port stays in the server profile. A server profile is meant to be shared by instances on
  DIFFERENT nodes (the same port on different machines); on one node it serves one instance
  (`client-server-profile-in-use` and the single `instance` field stand). Sharing one profile across
  nodes is the director's concern (Part 2), not built now.
- (b) Tags are on the server profile AND on the instance (`Tags` beside `ServerProfile` in its
  `instances.ini` section, the rule of (c), its key `server-bad-tags`); an instance shows the union,
  the profile's tags first, then its own, duplicates dropped (`SetInstanceTags`,
  `PUT /api/instances/{id}/tags`, the tables above).

*Decision (2026-11-20, slices 11 and 12): one tags key.* The instance's tags and the profile's
`[Server] Tags` obey one rule (`pai-core` `checks.rs`), so they share one refusal, `server-bad-tags`
(args `[reason, list, most, least chars, most chars]`, `field` `tags`), not a new `instance-bad-tags`:
one string per strings file and per fe locale, already there (`en_US.toml`, `cli.toml`); the
alternative, a second key with the same text, costs a string in three places for no difference a user
sees. A body of `PUT /api/instances/{id}/tags` the bff cannot read is 400 `tags-malformed` (the route's
body, as `server-malformed` is the server save's), not `instance-malformed`, which stays
`POST /api/instances`'s; the web UI never sends one, so it needs no string. Both match the tests in
`crates/bff/tests/instances.rs` and the manager's (`service.rs` `manager_instance_tags_e2e`).
- (c) The instance page shows the state, Start, Stop, Restart, start at boot and the associations (one
  server profile, the model profiles); the server form lives on the server profile's page.
- (d) The Profiles menu entries are "Server profiles" and "Model profiles".
- (e) After a profile save, the message names the running instances that use it (on this node at most
  one for a server profile), each linked to its page, from the save's `running`/`instance` (server)
  and `restart` (model); no Restart button on a profile page.

Hash routes (a preference; the web UI session's designer decides): `#/profiles/server`,
`#/profiles/server/<id>`, `#/profiles/model`, `#/profiles/model/<id>`, `#/instances/<id>`; an old
`#/models` opens `#/profiles/model`.

*Packaging.* llama.cpp's packages (deb, rpm, MSI) ship, copied only when missing: `models.ini` (empty,
was `presets.ini`), `server@default.ini` (now the server profile `default`, same content),
`assignments.ini` (`[default]`, `* = inherit`) and `instances.ini` (`[default]`,
`ServerProfile = default`). On the installed machine the user renames `presets.ini` and
`presets.ini.disabled` by hand and deletes `presets@*.ini`; `instances.ini` arrives with the package and
`server@default.ini` already is the profile. Windows: the same files in `%ProgramData%\llama.cpp\config\`,
read by the instances through that folder's ACL (all services read, `S-1-5-80-0`); `sync` from
`instances.ini`; type-checked only. The `.deb` and `.rpm` of the framework require the engine's build
revision that ships the record; the framework MSI's `LlamaCppMin` can name only the release, because
Windows Installer compares three version fields
([ProductVersion](https://learn.microsoft.com/en-us/windows/win32/msi/productversion)). An engine MSI of
the same release without the record therefore installs beside it: the manager keeps the services, lists
no instance, logs it, and the launch refuses naming `instances.ini`, until the engine MSI is installed
again (same-version upgrades are allowed) or the next llama.cpp release raises the minimum. macOS (`Direct`): the per-user `presets.ini` pair becomes
`models.ini` likewise; `server.ini` stays; no instances.

*(g') GUI and CLI.* They keep acting on `default` only: its server profile is the one `instances.ini`
names (read through `Instances()`), its model profiles the pool as today; choosing an instance or a
profile waits until asked.

*Slice 13's decisions (2026-11-20, architect; each a preference unless sourced).* The slice also
carries two user requirements of 2026-11-19 (`PLAN.md` item 13): the About place (every installed
version) and a navigation of hosts holding their instances.

- **`Instances()` gains `server_profile`** now, after `engine` (D-Bus `a(sssqasas)`, pipe field
  `server_profile`), the `ServerProfile` of the instance's `instances.ini` section verbatim, also when
  its file is missing (then port 0, as today). It was added under protocol 3, then in no release, so it bumped nothing. Every client that needs an instance's server file asks `Instances()`
  and reads `server@<server_profile>.ini`:
  - `pai-app` `ServerControl` (`ConfigFile::Server`, `server_control.rs` 154) for `INSTANCE`, so the
    GUI and `pai`; and the import's target (`migration.rs` 74), which writes the per-user `server.ini`
    to that name and judges "the manager already has it" on that name. `Direct` (macOS) keeps
    `server.ini`.
  - The bff's server document, `GET`/`PUT /api/instances/{id}/server` (`crates/bff/src/server.rs` 42,
    616): the route stays where it is (its move to `/api/profiles/server/{id}` is slice 14's).
  - Failures, closed: `default` (or `{id}`) not in the list is `NoInstance` (the bff's 404
    `client-no-instance`); an `Instances()` that fails is its error (unreachable 503, an older
    manager's `Other` 502 `client-other`, the GUI its usual refusal), never a fall back to
    `server@<id>.ini`, which would read or write a file the instance does not use.
- **The installed versions are files the packages ship**, read by the bff. Each engine package and
  each GPU runtime package installs one file, `versions/<package>`, holding its own package version
  (one line, as `xtask package` gives it to the package): Linux
  `/usr/share/private-ai/llama.cpp/versions/{llama.cpp,llama.cpp-rocm,llama.cpp-cuda,llama.cpp-vulkan}`,
  each file owned by its own package (`components::of` maps `versions/<package>` to the component whose
  `package()` it is, ahead of the `usr/share/private-ai/llama.cpp/` rule); Windows
  `<InstallDir>\share\versions\` in llama.cpp's one MSI (`InstallDir` from `HKLM\Software\llama.cpp`,
  `paths::engine_install_dir`): `llama.cpp` with the MSI's version, and one file per runtime the
  package bundles, named as the Linux package (`llama.cpp-rocm`, `-cuda`, `-vulkan`), holding
  `components::dist_version` of the dist it was bundled from (empty when the dist is outside the
  layout). macOS: none (no bff). The framework's version is the bff's own (`CARGO_PKG_VERSION`, as
  `GET /api/version`): the packages pin the framework to one version.

  | Option for reading the versions | Cost | Risk | Verdict |
  | --- | --- | --- | --- |
  | **A. One version file per package, the bff reads the directory** | xtask writes the files (Linux, Windows), one `of` rule, a pure reader in `pai-core` | A file can only say what our build shipped: a hand-copied library is not seen (not a package, not in scope); packages built before this slice show no engine until reinstalled | **Chosen**: one mechanism on both OSes, no process spawned, no deb or rpm question, tested on a temp dir |
  | B. The package database (`dpkg-query -W`, `rpm -q --qf`) on Linux, registry values the MSI writes on Windows | No Linux packaging change | Two mechanisms; a machine can have both tools (this one has `/usr/bin/rpm` beside dpkg), so which database owns the install is a guess; rpm renders epoch and release apart from dpkg; a process per request | Rejected |
  | C. The manager reads, behind a new unauthenticated `Versions()` | Ready for the hub's remote nodes | A protocol method for public data the bff can read itself (Linux `/usr/share` under `ProtectSystem=strict` stays readable, systemd.exec(5); Windows' `Program Files` and `HKLM\Software` are readable by Users) | Waits for step 14: the reader lives in `pai-core`, so the remote node's manager wraps it then |

  The reader (`pai_core::versions::installed(dir)`): every regular file whose name is `llama.cpp` or
  `llama.cpp-<a-z0-9>+`, at most 128 bytes, its first line trimmed, printable ASCII, else the entry is
  skipped; empty is `null`. No directory (a tree build, an older package, no engine installed) gives
  no engine. The engine is listed only when its own file `llama.cpp` is there; its backends are the
  other files, sorted by name. Read at each request (an engine upgrade does not restart the bff). Trust:
  the directory is root's (Windows: the MSI's, under `Program Files`), the same trust as the binaries
  beside it; the reply is public package data, shown only to a session.
- **`GET /api/node`** (behind a session, 401 `session-required`, asks the manager nothing, moves no idle
  deadline, as `GET /api/version`):

      {"name": "<host name>", "api": "/api", "version": "2.99.1",
       "engines": [{"engine": "llama.cpp", "version": "1:1.1.0+pai4",
                    "backends": [{"name": "cuda", "version": "13.5.0+nccl.2.32.3"},
                                 {"name": "rocm", "version": "10.1.0"},
                                 {"name": "vulkan", "version": "1.4.363.1"}]}]}

  `name` is `listen::hostname()` (the DNS host name on Windows), `localhost` when it is empty; a
  backend's `name` is the package suffix (the display names are the fe's strings); `engines` is `[]`
  when none is found, `backends` `[]` for a CPU-only engine. No error case but 401: a missing or
  unreadable file is left out. Versions live here, not in a route of their own: About and the
  navigation read one document; whether hub mode's `GET /api/nodes` carries `engines` is step 14's.
- **`GET /api/instances` items gain `boot`**: `true`/`false` from `BootEnabled(id)` (unauthenticated,
  as the list's `Status`), `null` when that one read fails; a failed boot read never fails or shortens
  the list. `GET /api/instances/{id}/boot` stays (the instance page and after a `PUT`).
- *As built (2026-11-20 review, accepted):* `Instances()` answers in id order, as `ListInstances`
  (`service.rs`), not the record's; a section naming no `ServerProfile` answers `""` on the wire and
  the clients leave that row out (`client/dbus.rs`, `client/pipe.rs`), so its server file is
  `NoInstance` and the bff's list, driven by `ListInstances`, still shows the id with port 0 and no
  tags; an older manager's row shape is `Other`. The GUI's shown path asks `Instances()` and falls
  back to `server@default.ini` for display only, never for a read or write.

**Slice 13 done when** (test first; Linux, the Windows code type-checked):
`pai-manager`: an instance whose section names `big` lists `server_profile` `big` with `big`'s port, on
D-Bus and the pipe; a missing profile file lists the name with port 0. `pai-app`: with a fake client
whose `Instances()` names `big` for `default`, the server read and save go to `server@big.ini` and no
call names `server@default.ini`; `Instances()` failing reads and writes nothing; `default` absent is
`NoInstance`; the import writes `server.ini` to `server@big.ini`. `pai-bff`: `GET`/`PUT
/api/instances/default/server` read and write `server@big.ini`; an id absent from `Instances()` is 404,
`Instances()` unavailable 503; `GET /api/node` is 401 without a session and, from a versions-directory
seam, the document above; a missing directory gives `engines: []`, a file over 128 bytes, with a
control character or a foreign name is skipped, an engine file alone gives `backends: []`; list items
carry `boot`, `null` when one `BootEnabled` fails, the list still 200. `xtask`: the `.deb` and `.rpm` of
`llama.cpp` and of each runtime hold their own `versions/<package>` file with the package's version;
the Windows staging holds `share\versions\llama.cpp` and one file per bundled runtime with its dist
version. Each crate's clippy and fmt green.

*Slice 14's decisions (2026-11-20, architect; each a preference unless sourced).*

- **Manager calls**, each with its `As` form, `configure`, the `writing` lock, one action record
  (`create_server_profile`, `delete_server_profile`, target the profile), in this order, a refusal
  writing nothing:
  - `CreateServerProfile(engine, profile, port)`: `authorize_as`; `engine` other than `llama.cpp`
    (the one engine the manager serves) is `Invalid(unknown-engine [engine])`; a profile name that
    fails `paths::valid_instance_id` (the rule `config_file` already applies to `server@<x>.ini`, so
    no name builds a path outside the engine directory) is `Invalid(server-profile-bad-id [profile])`;
    any entry already at `server@<profile>.ini` (`symlink_metadata`, so a dangling link counts) is the
    new `ServerProfileExists(profile)`. Writes `render_for(&ServerConfig { port, ..Default }, true)`
    with `write_served_file` (mode 0640, group `pai`, as a save), `port` `0` = `None`; no address or
    cap check (answer 2). The check-then-write is safe because every manager write holds `writing`.
    `WriteFile` of a new `server@<x>.ini` still creates one too; Create adds the never-overwrite answer.
  - `DeleteServerProfile(engine, profile)`: `authorize_as`; `unknown-engine`; a bad name or no file is
    `NoServerProfile(profile)`; `instances.ini` read with `read_record` (absent = no instance, any other
    failure `Io`, never "unused"), a section naming it is `ServerProfileInUse(profile, instance)`;
    then `remove_file`. No special case for `default`: in use it is refused like any other; unused, it
    serves nothing, and a package that copies it when missing may bring it back, also harmless.
  - `ServerProfiles()`: unauthenticated, as `Instances()`; every `server@<x>.ini` whose name passes
    `config_file`, sorted by id, `port` as `Instances()` (default when unset), `tags` the profile's,
    `instance` the first section naming it. It exposes ports, tags and names of unused profiles to any
    local caller, the class of data `Instances()` already gives for used ones; it never reads past
    `[Server]` keys, so `OpencodeApiKey` stays behind `control`.
- **Errors and keys.** New `ManagerError::ServerProfileExists(profile)` (`error_reply`, `error_kind`,
  `ClientError::ServerProfileExists`, `client-server-profile-exists` `{0}` in both strings files and
  `client.rs`'s key table). `unknown-engine` and `server-profile-bad-id` join `checks::KEYS` with one
  value each, both strings files (slice 16's `CreateInstance` reuses `unknown-engine`). The protocol was not raised (3 then).
- **Wire.** D-Bus `CreateServerProfile(ssq)`, `DeleteServerProfile(ss)`, `ServerProfiles() ->
  a(ssqass)`, `CreateServerProfileAs(sssq)`, `DeleteServerProfileAs(sss)` (principal first, as every
  `As`). Pipe: `{"method": "CreateServerProfile", "engine", "profile", "port"}`, `port` an integer
  0 to 65535 (any other type or missing field `BadRequest`), `DeleteServerProfile {engine, profile}`,
  their `As` with `principal`, `ServerProfiles` answering an array of `{id, engine, port, tags,
  instance}`. `ManagerClient` gains `create_server_profile(engine, profile, port: Option<u16>)`,
  `delete_server_profile(engine, profile)` and `server_profiles() -> Vec<ServerProfileInfo>`
  (`instance: Option<String>`, `""` read as `None`), each with the default body `Other` as its
  siblings; the D-Bus and pipe clients pick the `As` name when `acting_for` set a principal.
- **bff routes**, each 401 `session-required` with no session and nothing asked, `sessions.current`
  (a page read or a write moves the idle deadline; only polls `peek`), `NotAuthorized` 403
  `session-not-administrator` ending the session, no manager 503 `client-unavailable`, a timeout 503
  as `PUT /api/instances/{id}/tags` (a retried create answers 409, a retried delete 404, so the
  ambiguity is visible), anything else 502 `client-other`:
  - `GET /api/profiles/server`: `ServerProfiles()` as the bff's own account; the (f') row.
  - `POST /api/profiles/server` `{"engine", "id", "port"?}`: the bff checks first, the manager again:
    400 `server-profile-malformed` for a body it cannot read (no string: the web UI never sends one,
    as `tags-malformed`), 422 `unknown-engine` `field` `engine`, 422 `server-profile-bad-id` `field`
    `id`, 422 `not-whole-number-in-range` `field` `port` (args as the server save's `Port`); 201
    `{id}`; 409 `client-server-profile-exists` `[id]`.
  - `DELETE /api/profiles/server/{id}`: 204; 404 `client-no-server-profile` `[id]`; 409
    `client-server-profile-in-use` `[profile, instance]`. The engine is `llama.cpp` (one per node).
  - `GET`/`PUT /api/profiles/server/{id}`: today's document and save keyed by the profile
    (`server@<id>.ini`, read and written `As`), plus answer 1's `instance` from `Instances()` (its
    failure is its error, never `null`, which would offer Delete); `running` is `Status(instance)`,
    `false` when unused; a missing file or bad name 404 `client-no-server-profile` `[id]`.
    `defaults.StateDir` is the using instance's folder, `null` when unused (the folder belongs to
    whichever instance runs it; never the bare root).
- **The old route stays.** `GET`/`PUT /api/instances/{id}/server` keep working unchanged (the fe's
  `ServerSection.tsx` 45 and `ServerForm.tsx` 366 call them). Moving the form to the server profile's
  page is (c)'s web UI and needs the designer's brief, so it is slice 17's; that slice switches the fe
  to `/api/profiles/server/{id}` and removes the old route in the same window. Slice 14 is backend only.
- **GUI and `pai`**: nothing now ((g')).
- *As built (2026-11-20 review, accepted):* a `server@<x>.ini` that cannot be read lists with port 0
  and no tags (`service.rs` `server_profiles`), as `Instances()` answers a missing file; the bff
  checks a create's `port` as an integer (`as_i64`), so a string or fraction is 400
  `server-profile-malformed`, not 422; a create or delete that outlives the write timeout answers 503
  `client-unavailable` (`server_profiles.rs`), as `control.rs` does, with no 504 split.

**Slice 14 done when** (test first; Linux, the Windows code type-checked): `pai-manager`, on D-Bus and
the pipe: Create writes `server@x.ini` with the given port (port 0: no `Port` line), mode 0640 group
`pai`, and lists in `ServerProfiles()`; a second Create of `x`, an existing file of other bytes or a
dangling link is `ServerProfileExists` and the bytes stay; `../x`, `X`, `a_b` and an engine `vllm`
are refused with their keys and nothing is created anywhere; Delete removes an unused profile, refuses
one an instance's section names (`ServerProfileInUse` naming it, file kept), a missing one
(`NoServerProfile`), and, with `instances.ini` unreadable, answers `Io` and keeps the file; a caller
without `configure`, and an `As` for a non-member or from a non-bff caller, change nothing; each call
writes one action record. `pai-core`: the new error decodes, its text and the two new keys are in both
strings files. `pai-bff`: the four routes answer 401 without a session with the manager not called;
the list, create, delete and the profile document answer the codes above from a fake client; the
document of `big` used by `default` carries `instance: "default"` and its PUT writes `server@big.ini`;
an unused profile's document has `instance: null`, `defaults.StateDir: null`, PUT `running: false`;
`/api/instances/default/server` still answers as before. Clippy and fmt green per crate.
Mutants (security code): `create_server_profile`, `delete_server_profile` and their pipe parse in the
manager (the gate, the never-overwrite, the in-use and `Io` refusals, the name rule), and the session
gate of the four bff routes.

*GPU distribution on the model profile page (`PLAN.md` item 13, fe brief 02 row 2f; architect,
2026-11-20; each a preference unless sourced).* The web edits a model profile's `device`, `split-mode`
and `tensor-split` as the GUI's GPU table does (`crates/app/src/gpu_split.rs`: the table and its four
states stay the GUI's; the web UI rebuilds them from the device list below). Two slices, **G1** then
**G2**, both after slice 14 is committed: they touch the same files (`checks.rs` `KEYS`, both strings
files, `client.rs`, `dbus.rs`, `pipe.rs`, `service.rs`, the bff router), so running beside it only buys
merge conflicts.

1. **Where the device list comes from: a manager read, `Devices()` and `DevicesAs(principal)`.**
   - *Options.* (a) The bff probes itself: rejected. It runs no engine and, on Linux, the system user
     `private-ai-bff` is in neither `render` nor `video`, so ROCm and most GPU nodes would list nothing;
     adding it would give the network-facing process GPU device access to read one list. It would also
     duplicate the manager's probe and cache, and across machines (Part 2) the devices are the node's,
     which only the node's manager can see. (b) A manager read with no authorization, as `Instances()`:
     any local account could then make root (LocalSystem) spawn the engine, again on every call while
     the probe fails. (c) **Chosen**: `Devices()` under `control` (the quiet check, no interaction, as
     `Status`) and `DevicesAs(principal)` as every `As` method (the bff's account only, a current member
     of `pai`; otherwise `NotAuthorized`, the session ends). A refused call runs no probe. Not recorded
     (a read), not under `writing`.
   - *The probe is the memory check's* (slice 10b-3, `service.rs` `ProbedGpus`), widened, not doubled:
     the cache holds the parsed `Vec<DeviceOption>` and the probe's time instead of the reduced pool;
     `gpus()` returns `gpu_pool` of it, `None` when that is empty (the memory check is unchanged). A run
     that completed and parsed at least one device line (the CPU line counts) is cached, so a CPU-only or
     iGPU-only node probes once; a spawn failure, a kill at `GPU_PROBE_TIMEOUT` or no device line at all
     stays uncached, as today. Probes are serialized: a second caller waits for the running probe and
     reads its result (a mutex held across the run, the cache re-read after taking it), so no caller can
     have more than one engine child running. The args are fixed (`--list-devices`), the exe is
     `paths::llama_server_exe()`: nothing from a caller reaches the command line.
   - *An entry*: `id` (the token `device` takes, as the probe prints it: `ROCm0`; llama.cpp matches it
     case-insensitively, `striequals` in `ggml_backend_dev_by_name`, `ggml/src/ggml-backend-reg.cpp` in
     v1.0.0), `name` (`DeviceOption.name`, the product name), `backend` (the id without its trailing
     digits, case kept: `ROCm`, `CUDA`, `Vulkan`), `total_mib`, `free_mib` (free AT THE PROBE: the cache
     lives until the manager restarts or the engine exe changes, so it is shown with `probed_at`, never
     as now). Every device the probe lists except the CPU pseudo-device (`DeviceOption::is_cpu`; llama.cpp
     refuses CPU in `device`, `common/arg.cpp` `parse_device_list`), in probe order, the duplicate views
     of one card (CUDA0 and Vulkan1) and integrated GPUs included: the GUI's table lists the same rows.
     Source of truth: the engine's own `--list-devices`, run as the manager. Caveat, as for the memory
     check: the instance runs as `private-ai` (Windows: its virtual account), which could see fewer
     devices than root; untested.
   - *Wire.* D-Bus `Devices() -> (t, a(ssstt))`: `probed_at` Unix seconds UTC (0 = no probe answered),
     then `(id, name, backend, total_mib, free_mib)`; `DevicesAs(s) ->` the same. Pipe: `{"method":
     "Devices"}`, `{"method": "DevicesAs", "principal"}`, answering `{"probed_at", "devices": [{"id",
     "name", "backend", "total_mib", "free_mib"}]}`. `ManagerClient::devices() -> Result<NodeDevices,
     ClientError>` (`probed_at: Option<u64>`, `0` read as `None`; `devices: Vec<DeviceInfo>`), default
     body `Other` as its siblings; the D-Bus and pipe clients pick `DevicesAs` when `acting_for` set a
     principal. The protocol was not raised (3 then, in no release). A cold probe can last up to
     `GPU_PROBE_TIMEOUT` (30 s): zbus sets no method timeout unless asked (zbus 5.19.0,
     `connection/builder.rs`, `method_timeout: None`); dbus-daemon's own `reply_timeout` default is
     unverified. If a transport cuts the call, the probe still finishes and caches, and the next read is
     instant.

2. **The bff route: `GET /api/node/devices`** (beside `GET /api/node`; per node, so Part 2's node
   prefix fits it unchanged). 401 `session-required` with no session, the manager not connected to; a
   page read, so `sessions.current` (moves the idle deadline: the profile page fetches it once when it
   opens, never polls); `DevicesAs` as the signed-in user; `NotAuthorized` 403 `session-not-administrator`
   ending the session; no manager or no answer within `DEVICES_TIMEOUT` (`GPU_PROBE_TIMEOUT` plus 5 s,
   longer than a read's 5 s `MANAGER_TIMEOUT` for the cold probe) 503 `client-unavailable`, as the other
   reads; anything else 502 `client-other`. 200:

   ```json
   {"probedAt": "2026-11-20T09:14:03Z",
    "devices": [
      {"id": "ROCm0",   "name": "AMD Radeon AI PRO R9700",       "backend": "ROCm",   "totalMib": 32624, "freeMib": 32420},
      {"id": "CUDA0",   "name": "NVIDIA GeForce RTX 4070 SUPER", "backend": "CUDA",   "totalMib": 12281, "freeMib": 10844},
      {"id": "Vulkan0", "name": "AMD Radeon AI PRO R9700",       "backend": "Vulkan", "totalMib": 32624, "freeMib": 32420}]}
   ```

   Probe order, CPU left out, `probedAt` RFC 3339 UTC. No probe answer (no engine, a kill, no device
   line) is 200 `{"probedAt": null, "devices": []}`, and a CPU-only node is `devices: []` with a time:
   either way nothing to distribute, never an error page. The ids a profile names that the list lacks
   are the web UI's to show (as the GUI keeps a `(custom)` row, `crates/app/src/devices.rs`
   `build_options`), not the route's.

3. **The save path.** `device`, `split-mode` and `tensor-split` move from
   `checks::MODEL_PROFILE_KEYS_NOT_ON_WEB` to `checks::WEB_MODEL_PROFILE_KEYS` (a "GPU distribution card"
   group); `pai-app`'s `web_key_lists_are_exactly_what_render_section_writes` keeps pinning the union.
   The body carries them as strings, as every key (`"device": "ROCm0,CUDA0"`, `"tensor-split": "3,1"`,
   `"split-mode": "layer"`), the save `PUT /api/profiles/model/{id}` unchanged otherwise. What exists:
   `split-mode` is in `MODEL_PROFILE_ENUM_KEYS` (`not-one-of`), and `moe_cache_split` refuses a positive
   `moe-cache-mib` under `tensor` (`moe-cache-with-tensor-split`). There is **no** device-name check and
   **no** tensor-split check today (`checks.rs`), and both values make the model fail to load, so G1 adds
   two rules to `model_profile_section` (the manager judges; the bff maps the refusal to 422 with its
   key and `field` as every check key):
   - `device_list(key, value)`, for `device` and also `device-draft` and `mmproj-device` (already on
     the web, same parser): split on `,`; every entry non-empty, with no whitespace (llama.cpp does not
     trim an entry: `ROCm0, ROCm1` is `invalid device:  ROCm1`, `string_split` then `parse_device_list`,
     `common/arg.cpp` v1.0.0), none of `; # =`, not `CPU` in any case; `none` only alone. Key
     `device-bad-name` `[key, entry]`.
   - `tensor_split(value)`: entries split on `,` or `/` (llama.cpp's regex `[,/]+`), at most 15 (it
     throws at `>= llama_max_devices()`, 16, `common/arg.cpp`, `src/llama.cpp`), each a finite number
     `>= 0` (`std::stof` throws on a non-number; a negative weight is refused as nonsense, a preference).
     Key `tensor-split-format` `[value]`.
   - **Not judged against the probed list** (options: refuse an id the probe lacks, or skip when the
     probe failed). A card can vanish for a while (the ROCm runtime missing turns ROCm0 into Vulkan only,
     the "ROCm availability" note in `crates/app/src/devices.rs`), and since the rules run on a whole
     changed section, that would block saving any other key of every profile naming it, the GUI's
     included (it saves through the same manager and keeps unknown ids on purpose). The probe also runs
     as root, not as the instance. So a well-formed unknown id saves; the web UI flags it. The GUI's
     warnings (`split-tensor-no-gpu`, `split-tensor-mixed-backends`) stay warnings, the UI's.
   - The memory check still counts every card of the node, whatever `device` says (user, 2026-11-17;
     superseded 2026-11-21: only the server profile's `Devices`, "Resources belong to the server profile").

4. **Done when** (test first; Linux, the Windows code type-checked).
   - **G1** (`pai-core`, `pai-bff`): the three keys are in `WEB_MODEL_PROFILE_KEYS` and out of the
     other list, `pai-app`'s pin test green; `device-bad-name` and `tensor-split-format` in `KEYS`, both
     strings files and decode; refused, each naming its key: `device = ROCm0, ROCm1`, `CPU`, `cpu`,
     `ROCm0,,CUDA0`, `none,ROCm0`, `ROCm0;x`, `device-draft = a b`, `tensor-split = 3,x`, `-1,1`, `inf`,
     sixteen entries; accepted: `ROCm7` (not in any probe), `none`, `3/1`, `1.5,0`, fifteen entries. The
     bff's PUT saves `device`, `split-mode`, `tensor-split` from the body and answers 422 with the key
     and `field` from a refusing fake; `moe-cache-mib = 4096` with `split-mode = tensor` is still
     refused through it.
   - **G2** (`pai-manager`, `pai-core`, `pai-bff`): with the fake exe of `tests/gpu_probe.rs` printing
     `BLOCK`, `Devices()` answers its non-CPU lines in order with id, name, backend, both sizes and a
     non-zero time, and a `Devices()` plus a memory-checked write run the exe once; `NO_CARD` answers
     `[]` with a time and is cached (memory check still `None`); a killed or silent probe answers `[]`
     with time 0 and is not cached; two `Devices()` at once run the exe once; a caller without `control`,
     and `DevicesAs` from a non-bff caller or for a non-member, are `NotAuthorized` with the exe's
     counter at 0; D-Bus and pipe answer the same. The bff route answers 401 without a session (manager
     not called), the JSON above from a fake, `[]` and `null`, 403 ending the session, 503 for no manager
     and for an answer past its deadline, and moves the idle deadline. Clippy and fmt green per crate.
   - **Mutants** (security code): the gate of `Devices`/`DevicesAs` (`authorize`, `authorize_as`, the
     pipe parse of `DevicesAs` and its principal) and the route's session gate. Not security code: the
     two value rules and the key move (the move is pinned by `pai-app`'s test, the rules by their cases),
     the probe's cache and serialization.
   - **Decided by the user (2026-11-20)**: the memory check still counts every GPU of the node, not only
     those a profile's `device` names (the 2026-11-17 rule stands; superseded 2026-11-21 by the server
     profile's `Devices`, "Resources belong to the server profile"); no refresh: the page shows each
     card's free memory as of `probedAt`.
   - **As built (G1+G2 reviewed, 2026-11-21, uncommitted).** Met: the key move, both keys in `KEYS`
     and both strings files, `Devices`/`DevicesAs` under the quiet `control` check and the `As` gate
     (`service.rs` `Manager::devices`, `authorize_quietly`), the wire on D-Bus and pipe, the cache widened
     not doubled (`ProbedGpus::probe`), the route (`bff/src/node.rs` `devices`, `DEVICES_TIMEOUT` 35 s).
     Four rulings, each changing the design above:
     (a) *The device rule judges the value llama.cpp reads*, not the raw line: the preset reader
     (`common/preset.cpp` `parse_ini_from_file`, v1.0.0) drops the spaces after `=`, ends the value at
     trailing `[ \t]*` before a `;`/`#`/newline, and cuts it at the first `;` or `#`; that is
     `RawSection::get` (`cut_comment`). So `raws`/`raw()` go; `device = ROCm0 ` and `device = ROCm0 ; note`
     are taken, `ROCm0, ROCm1` and `ROCm0, ` still refused. A body value with `;`/`#` is already 422
     `comment-markers` at the bff (`model_profiles.rs` ~880), so the `ROCm0;x` case of G1 is pinned there,
     not as `device-bad-name`; `=` stays refused in an entry.
     (b) *tensor-split splits as llama.cpp does*: a run of `,`/`/` is one separator and a trailing one
     ends the list (`common/arg.cpp` `-ts`, regex `[,/]+` with `sregex_token_iterator` -1, which yields
     an empty leading piece but no empty trailing suffix, [re.tokiter.incr]
     https://eel.is/c++draft/re.tokiter.incr); so `3,,1`, `3//1`, `3,1,` are taken, `,3` refused. The
     stricter number rule stays (preference): negative, `inf`, `nan` and `3x` (which `std::stof` reads
     as 3) refused, as nonsense or a typo, never a value the GUI writes.
     (c) *A probe that parsed only the CPU line is answered but not cached* (`[]` with its time; the
     memory check `None`), restoring 10b's retry: a GPU backend that failed once is read again at the
     next page open or memory-checked write. A CPU-only node pays one quick `--list-devices` per such
     call. A partial failure (ROCm down, Vulkan up) still caches until the exe changes or the manager
     restarts: accepted.
     (d) *A reader that waited takes the answer of the probe it waited for, failure included*: no
     second probe after a failed or CPU-only one, so no reader waits past one `GPU_PROBE_TIMEOUT` and
     N queued readers never run N probes back to back.

*Slice 15's decisions (2026-11-21, architect; each a preference unless sourced).*

- **The manager has everything.** `SetServerProfile`, `SetModelProfile` (with `*` for the whole pool)
  and their `As` forms are built with every refusal of (d') (`service.rs` `set_server_profile`,
  `set_model_profile`), on D-Bus, the pipe and `ManagerClient` (`set_server_profile`,
  `set_model_profile`, `acting_for`); `ReadFile` serves `assignments.ini` and the pool to any caller;
  `Instances()` carries `server_profile` (slice 13). No protocol change; slice 15 is `pai-core` (one
  pure function) and `pai-bff`.
- **One rule for "served", in `pai-core`.** New `assign::rows(enabled, disabled, assignment) ->
  (all, Vec<AssignmentRow { id, value, via_all, effective }>)`, pool order as `render`, built on
  `render`'s own `assigned` and `is_on`: `value` the explicit key (`none` when absent or a word the
  render ignores), `via_all` no explicit key and `*` honoured, `effective` exactly "rendered". A test
  pins that the ids with `effective` are the sections `render` emits after `[*]`, so the bff never
  re-implements the render. `all` is `inherit` when the render honours `*`, else `none`.
- **Routes**, each: 401 `session-required` with no session and the manager not asked;
  `sessions.current` (reads and writes move the idle deadline); the writes and the reads of
  `assignments.ini` and the pool `As` the signed-in user, `Instances()` and `Status` as the bff's own
  account (unauthenticated calls); `NotAuthorized` 403 `session-not-administrator` ending the session;
  no manager 503 `client-unavailable`; a write past `write_timeout` 503 `client-unavailable` (slice 14's
  as-built rule, not the contract's 504: the docs agent aligns `fe/briefs/api-contract.md`); anything
  else 502 `client-other`. A refusal with `args` answers them as the manager gave them.
  - `PUT /api/instances/{id}/profiles/server` `{"serverProfile": string}` -> 200 `{running}`. 400
    `server-profile-malformed` for a body it cannot read (as slice 14's create); 404
    `client-no-instance`, 404 `client-no-server-profile` `[profile]`, 409 `client-server-profile-in-use`
    `[profile, instance]`, 422 `client-address-in-use`, `client-unresolvable-host`,
    `load-on-startup-over-max` with `field` `serverProfile`. `running`: the bff reads `Instances()`
    before the call; true when the instance named another profile (or that read failed) and `Status`
    after the call is `active` or `activating`, or `Status` failed (the safe answer); a switch to the
    profile it already runs is `false`.
  - `GET /api/instances/{id}/profiles/model` -> 200 `{"all", "profiles": [rows]}`: each row the pool
    row (`id`, `engine`, `engineAvailable`, `enabled`, `model`, without `assignments`) plus `value`,
    `viaAll`, `effective` from `assign::rows`; 404 `client-no-instance` when `Instances()` lacks the id;
    the pool list's errors otherwise. A page read, polled never.
  - `PUT /api/instances/{id}/profiles/model/{profile}` `{"value": "none"|"inherit"|"on"|"off"}` -> 200
    `{effective, running}`. 400 `assignment-malformed` for an unreadable body or a non-string value; 422
    `model-profile-bad-value` `[value]` `field` `value` for another string (the bff checks first, the
    manager again); `{profile}` `*` is 404 `no-model-profile-named` (the whole pool goes through the
    next route only); 404 `client-no-instance`, 404 `no-model-profile-named` `[profile]`; the resource
    refusals 422 with their `args` and no `field` (`model-profile-over-memory`,
    `model-profile-model-missing`, `load-on-startup-*`). No revision, never 409 ((j) 7). The bff reads
    the pool and `assignments.ini` before and after the write: `effective` is the after-read's (the
    fresh value whatever another tab did); `running` is true when before and after differ and `Status`
    is `active`/`activating`. An after-read that fails leaves the write standing: 200 with `effective`
    from the before-read and the value, `running` true.
  - `PUT /api/instances/{id}/profiles/model` `{"all": "inherit"|"none"}` -> 200 `{running}`
    (`SetModelProfile(instance, "*", all)`): 400 `assignment-malformed`, 422 `model-profile-bad-value`
    `field` `all` for another string, 404 `client-no-instance`, the resource refusals; `running` true
    when the set of effective ids changed and the instance runs.
- **Additions to served replies** (additive: the fe's type guards check fields present and ignore the
  rest, `fe/src/ModelProfiles.tsx` 40, so nothing it reads breaks):
  - `GET /api/profiles/model` rows gain `assignments: [{instance, value, viaAll, effective}]`, sorted by
    instance, every instance of `Instances()` with an explicit key or covered by `*` ((j) 5); a section
    of `assignments.ini` naming no instance is not listed. `assignments.ini` unreadable fails the list
    (502 `client-other`), never an empty map.
  - The 200 of `PUT /api/profiles/model/{id}` and of `.../enabled` gain `restart: [ids]`, sorted: the
    instances where the profile is `effective` before the write (the save) or before or after it (the
    switch, the after side computed from the same before-read with the switch flipped), whose `Status`
    is `active`/`activating`. `running` becomes `restart` non-empty, or true with `restart: []` when a
    read failed. This replaces today's "any instance up" (`model_profiles.rs` `running`), and fixes its
    blind spot: a switched-off profile served by an `on` override now names its instance.
  - `GET /api/instances` items gain `serverProfile` (`Instances()`'s, `null` when that call failed and
    the row is absent). `removable` waits for slice 16.
- **Security code (mutants):** the session gate of the four new routes (no session, manager never
  asked; 403 ends the session) and that both writes go `As` the signed-in user (a mutant dropping
  `acting_for` must fail a test: the fake client records the principal). Not security code:
  `assign::rows`, the `restart`/`running` derivation, the body parse (the manager re-judges every
  value under `configure`). Trust: unchanged from (d'); the bff vouches as before.
- **The web UI needs a slice (the designer's brief, slice 17's instance page and assignment table);
  the backend lands alone**: every route is new and every reply change additive.

**Slice 15 done when** (test first; Linux, the Windows code type-checked): `pai-core`: `assign::rows`
for `*` alone, explicit over `*`, `on` with the switch off, `off` under `*`, a hand-edited `* = on`, an
id in both pool files, no section; its `effective` ids equal `render`'s sections. `pai-bff`, from a
fake client recording each call and principal: the four routes answer 401 with no call made, 403
ending the session on `NotAuthorized`; the server switch answers `{running: true}` for a running
instance switched to another profile, `false` when stopped or already on it, each refusal of the list
with its status, key, `args` and `field`, and `SetServerProfileAs` carries the principal; the
instance's model rows carry `value`, `viaAll`, `effective` and `all` as `assign::rows` gives them, 404
for an unknown instance; the assignment PUT's 200 has the after-read's `effective`, `running` only when
`effective` changed on a running instance, `*` in the path is 404 and never reaches the manager, a bad
value 422 before any call; the `all` PUT calls `SetModelProfileAs(id, "*", value)`; pool rows carry
`assignments` sorted, an orphan section left out; the save and the switch answer `restart` with the
running instances the profile is (or becomes) effective on, `[]` plus `running: true` when a `Status`
fails; `GET /api/instances` carries `serverProfile`. Clippy and fmt green per crate; mutants on the
security code above.

*As built (slice 15 reviewed, 2026-11-21, uncommitted).* Met: `assign::rows` beside `render` with the
equality test; the four routes in `crates/bff/src/instance_profiles.rs` (gate first, writes and file
reads `As`, `Instances()`/`Status` on the bff's own connect, `*` in the path 404 before any call, bad
values 422 first); the pool rows' `assignments` filtered by `Instances()` (`model_profiles.rs` 234);
`restart` from `served` before/after, stale sections dropped by the manager's `ListInstances`
(`restarted`, 640); `serverProfile` in `GET /api/instances` (`lib.rs` 541). Accepted deviations: a
`NotAuthorized` on the bff's OWN call (`Instances()`, `Status`) is 502 `client-not-authorized` with the
session kept (`own_refused`, 671; the precedent of `control.rs` 320): only a refusal of an `As` call
ends a session; the server switch with `Instances()` unreadable answers `running: true` without asking
`Status` (safe); an after-read that fails answers `effective` from the text the write leaves
(`written`), not the before-read. Ruled out: `star_inherits` (537), a restart offered for an `on`/`off`
under `* = inherit` that leaves `effective` unchanged; the render emits the same sections, so the
router's file is the same; `running` stays "the effective set changed and the instance runs". Ruled
out: the save's `None if !changed => list_instances()` (`model_profiles.rs` 1062): no record means
no instance is given the profile, so `restart: []` and no state asked.

*Slice 16's decisions (2026-11-21, architect; each a preference unless sourced).*

- **One round**, the size of slice 14: the two manager methods with their `As` forms on D-Bus, the pipe
  and `ManagerClient` (`create_instance`, `remove_instance`), the start refusal, and the bff's two routes.
  Inside the round the tester orders: the start refusal first (a created instance has an empty render),
  then create, remove, the bff. If the red set is too big for one coder run, cut at the client: 16a the
  manager and its transports, 16b the bff. The protocol was not raised (3 then, in no release).
- **Refusals are keyed `Invalid` refusals, not new variants** (changed from (d) and (d')'s
  `InstanceExists`, `InstanceProtected`, `InstanceRunning`, `NoModelProfiles`): `Refusal` already crosses
  both transports and `ClientError` decodes it, so no `ManagerError`/`ClientError`/D-Bus/pipe arm is
  added four times. New keys in `checks.rs`'s list, `Refusal::text` and both strings files, one value
  each, the id: `instance-bad-id`, `instance-exists`, `instance-protected`, `instance-running`,
  `instance-no-model-profiles`.
- **`Start`, `Restart`**: after `existing_id`, before any service call (so a restart never stops a
  running instance it cannot start again), `instance-no-model-profiles` [id] when
  `launch::has_model_profiles_in(paths::instance_models(id))` is false; a missing render is refused
  (fails closed, the launch would refuse it anyway, `launch.rs` 247).
- **`CreateInstance(engine, id, serverProfile)`** `(sss)`, under `configure` and `writing`, one action
  record (target the id). Checks in order, each writing nothing: `unknown-engine` (`known_engine`);
  `instance-bad-id` [id] when `valid_instance_id` refuses (a refusal, not `InvalidId`: it is the create's
  input, 422 with a field); the record read with `read_record` (`Io` on a failure, never "absent");
  `instance-exists` [id] when a section has the id; `NoServerProfile` (`paths::instance_ini` none or no
  file); `ServerProfileInUse` (`record_holder`); `UnresolvableHost` and `AddressInUse` from
  `check_binding(&binding(profile), |_| false)`, which also judges `[Bff] Listen` (slice 8's walk: the
  new instance has no current profile to skip). No `ModelsMax` check: the render loads nothing. Writes,
  record last: (1) a stale `[id]` section of `assignments.ini`, only from a hand edit, deleted
  (`ini::text::delete_section`; no write when absent), so the new instance is assigned nothing; (2) the
  render `models@<id>.ini` from `render_of` (empty after (1)); (3) the section `[id]` with
  `ServerProfile = <profile>` appended to `instances.ini` (a newline first when the text does not end
  with one). The record write is the instance's birth: a failure before it leaves no instance, only a
  render no launch reads (rewritten by the next create of that id). **No service call** on either OS:
  systemd's template `llama.cpp@.service` serves any id and a new id has no `wants/` link, so boot is
  off; Windows creates `llama.cpp_<id>` at its first `Start` or `SetBootEnabled` with a demand start
  (`scm.rs` `start`, `windows.rs` `service_spec`), and `sync` at the manager's start. A link left by hand
  for a reused id is the administrator's.
- **`RemoveInstance(id)`** `(s)`, same guard and record. Checks: `InvalidId`; record read (`Io`);
  `NoInstance`; `instance-protected` for `default`; `Status` must be `inactive` or `failed`, anything
  else (and a `Status` failure, `Service`) `instance-running` or the error: never remove what cannot be
  seen stopped. Then, each step idempotent (absent is success), record last: (1) new
  `ServiceControl::remove(id)`; (2) the `assignments.ini` section; (3) `remove_file` of the render, its
  path from `paths::instance_models` (the id checked first: no path is built from an unchecked id);
  (4) the `instances.ini` section (`delete_section`). A failure halfway leaves a listed, stopped
  instance that a second remove finishes. Stay: the server profile, the model profiles, `state/<id>`
  (a later instance of that id finds its snapshots), the Windows log, the journal. Accepted race: a
  `Start` (which does not take `writing`) between the status check and (4) leaves a running unit with
  no record; `Stop` needs only a valid id, so it can still be stopped, and its launch, reading the
  record, fails `NoConfig` if it starts after (4).
- **`ServiceControl::remove`**. Linux (`SystemdService`, the manager runs as root, no `User=` in
  `private-ai-manager.service`, so systemd asks polkit nothing, as for today's `EnableUnitFiles`):
  `DisableUnitFiles([llama.cpp@<id>.service], false)`, `Reload`, then `ResetFailedUnit`, its error
  ignored (a unit not loaded has nothing to reset), so a reused id does not read `failed`
  ([org.freedesktop.systemd1(5)](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html)).
  Windows (`ScmService`): `gate.cancel(id)` first (a restart's delayed start would otherwise
  re-create the service through `start`), then `DeleteService`; `ERROR_SERVICE_DOES_NOT_EXIST` (1060,
  never started) and `ERROR_SERVICE_MARKED_FOR_DELETE` (1072) are success; a create of the same id
  while the service is marked fails at its `Start` with 1072 ((d)). Type-checked only.
- **The bff**, both routes behind the session gate (401 `session-required`, manager never asked),
  `sessions.current`, the call `As` the signed-in user under `write_timeout`, `NotAuthorized` 403
  `session-not-administrator` ending the session, no manager or past the deadline 503
  `client-unavailable`, else 502 `client-other` (slice 15's rules):
  - `POST /api/instances` `{"engine", "id", "serverProfile"}` -> 201 `{id}`. 400 `instance-malformed`;
    422 `unknown-engine` `field` `engine`, `instance-bad-id` `field` `id`; 409 `instance-exists` [id];
    404 `client-no-server-profile` [profile] (as slice 15's switch); 409 `client-server-profile-in-use`
    [profile, instance]; 422 `client-address-in-use` [instance], `client-unresolvable-host` [host], `field`
    `serverProfile`.
  - `DELETE /api/instances/{id}` -> 204. 404 `client-no-instance` (`NoInstance`, `InvalidId`); 409
    `instance-protected` [id], 409 `instance-running` [id]; 502 `client-service-failed` (`Service`, the
    message kept out of the body, as `control.rs`).
  - `POST .../start` and `.../restart`: 409 `instance-no-model-profiles` [id].
  - `GET /api/instances` items gain `removable`: `id != "default"` (the one protected id; whether it
    runs is `state`, and the DELETE refuses a running one). Additive.
- **Security code (mutants):** both methods' `configure` gate and principal (`As` carries it; a mutant
  dropping `authorize_as` or `acting_for` fails a test), `valid_instance_id` before any path (a `../x`
  id deletes and writes nothing), `default` protected, a running or unreadable state refused, record
  last in both orders; the bff's session gate and `As`. Not security code: the body parse, `removable`.
  Trust: unchanged from (d): a compromised bff can, during a member's session, create instances on free
  addresses and remove stopped ones other than `default`.
- **The web UI needs a slice** (slice 17, the designer's brief: a create form and a remove action);
  this round is backend only, every reply change additive. A `pai instance create|remove` waits until
  asked (default taken, user away (2026-11-21)).

**Slice 16 done when** (test first; Linux, the Windows code type-checked): `pai-manager`, on D-Bus and
the pipe, with fakes: `Start` and `Restart` of an instance whose render holds only `[*]`, or none, are
`instance-no-model-profiles` with no service call (no stop for `Restart`); `CreateInstance` writes the
section naming the profile, an empty render and no service call, its new instance listed by
`Instances()` and `BootEnabled` false, and each refusal above writes no file (`unknown-engine`, `instance-bad-id`
for `../x` and `A`, `instance-exists`, `NoServerProfile`, `ServerProfileInUse`, `AddressInUse` against an
instance and against `[Bff] Listen`, a non-`configure` caller); a stale `assignments.ini` section of the
id is gone after a create; `RemoveInstance` of a stopped instance calls `remove` once, then removes the
`assignments.ini` section, the render and the record section, leaving the profile and other instances'
bytes; `default`, an active, activating or deactivating one, a `Status` failure, an unknown or invalid
id each write nothing and call no `remove`; a `remove` failure leaves the record section and a second
call finishes; the systemd stand-in records `DisableUnitFiles`, `Reload`, `ResetFailedUnit` (its error
ignored). `pai-bff`, from the recording fake: both routes 401 with no call, 403 ending the session,
each refusal's status, key, `args` and `field`, `CreateInstanceAs`/`RemoveInstanceAs` carrying the
principal; start and restart 409 `instance-no-model-profiles`; `removable` false for `default` only.
Clippy, fmt and the Windows check green per crate; mutants on the security code above.

**As built** (reviewed 2026-11-21 against the uncommitted change; Linux tested, Windows `ScmService::remove`
type-checked only): every decision above is met. `Manager::start`, `restart` (`has_profiles` after
`existing_id`, before the service), `create_instance`, `remove_instance` and `append_record` (the
file's own line ending first when the record ends without one) in `crates/manager/src/manager/service.rs`;
`SystemdService::remove` in `manager/dbus.rs`, `ScmService::remove` in `manager/windows/scm.rs`; the
`As` forms on D-Bus and the pipe; the two routes in `crates/bff/src/instances.rs`, the 409 of a start or
restart in `crates/bff/src/control.rs`, `removable` in `crates/bff/src/lib.rs`.

**Slices** (replacing the old 4 to 14), each test first; Linux, the Windows code type-checked.

4. **The rename** (13a), no behaviour change, across `pai-core`, `pai-manager`, `pai-app`, `pai-cli`,
   `pai-config`, `pai-bff` and `xtask`: files, Rust names, strings keys, error keys, CLI, the bff's
   routes as in (f') (the server document moves to `/api/profiles/server/{id}`, `default` today), the
   shipped `models.ini`. The web UI renames `fe/` at the same pause, so the bff and the fe land in
   one window. Done when: `git grep -i preset crates xtask` finds only llama.cpp's words (`--models-preset`,
   `docs/preset.md`), bench data and test fixtures quoting them; each crate's tests, clippy and fmt are
   green; the package-content tests name `models.ini`; an old route answers 404.
5. **`instances.ini`**: `paths::instance_ids` from it, the launch through `ServerProfile`, `ConfigFile::ServerProfile`,
   read-only `instances.ini`, the shipped file, Windows `sync`. Done when: an instance whose section names
   `big` launches with `big`'s port; a `server@x.ini` no section names lists no instance; a client
   write of `instances.ini` is `BadFileName`; xtask's package tests name it.
6. **Checks on profiles in use** ((b') 1 to 3). `check_address`, `check_renders` and `check_contents`
   stop reading `server@<instance id>.ini`: each goes instance, then the profile its section names; an
   instance whose profile cannot be read is skipped, never judged on the defaults of a missing file.
   Until this slice and 13, `default`'s profile must be named `default`. Done when: two unused profiles
   with one port save; a profile in use colliding with another instance's is refused naming it; a
   section whose profile file is missing refuses no save; `ModelsMax` lowered on a profile in use is
   refused naming the instance, on an unused one accepted.
7. **`SetModelProfile`** (old 4; protocol 3, D-Bus and pipe). Done when: each value re-renders, an
   unknown model profile or instance is refused, a non-`configure` caller writes nothing.
8. **`SetServerProfile`**. The target profile is unused at that moment, so `check_address` as slice 6
   left it judges nothing: split the walk from its in-use test and judge the target's address against
   every other instance's profile and `[Bff] Listen`, leaving out the switching instance's current
   profile (slice 16's `CreateInstance` calls the same walk). Done when: each refusal of (d') writes
   nothing; an unused profile on another instance's port or on the web service's port is refused at the
   switch; a switch to a profile on the instance's own current port succeeds; a success rewrites the
   section and the next launch uses the new profile.
9. **The model-file check** (old 5). Each file of `model` (every shard) must be a regular file. A
   relative `model` resolves against `launch::instance_current_dir`, the cwd the router and its children
   inherit. A profile with `hf-repo`, `model-url` or `docker-repo` is not checked: llama.cpp downloads
   to `model` or replaces it with the cache path (`common/arg.cpp` 427-441, 480-535 in v1.0.0). The
   refusal names the first instance in id order; the check needs no server profile, so it also runs
   for an instance whose profile is missing. Only a file the write adds refuses ((b), "Which writes
   run them"). 10. **The estimate to `pai-core`, then the memory check** (old 6), as (b) 2: 10a, the
   header reader and the device parser to `pai-core`, done (1694064). 10b-1, `pai-core` only, pure:
   `gpu_pool`, `Gpu` and `is_integrated` move to `pai_core::devices` (`pai-app` re-exports);
   `Shape` gains the trained context uncapped and the f16 KV bytes per token; a function of the full-GPU
   bytes of a shape for a context and two cache types, and one of the usable bytes of a pool. Done
   when: the GUI's tests are unchanged and green; the figures for f16/q8_0/q4_0, a context of 0, an
   unreadable layout and a card seen by CUDA and Vulkan are pinned. 10b-2, the manager check with a test
   seam for the GPU totals, and `model-profile-over-memory` in `checks.rs`'s keys and both strings
   files. Done when: an over profile switched on, assigned, or saved larger (its `ctx-size`, a cache
   type, `[*]`'s `ctx-size`) is refused naming the first instance, nothing written; a save of another
   key of an already-over profile, a switch off, a fetch-key profile, a non-GGUF `model`, no GPUs land.
   10b-3, the real probe (timeout, cache by exe path and mtime, failure not cached). Done when: a fake
   exe printing a device block gives the totals once for two checks, a changed mtime probes again, a
   hanging one is killed and skipped. 10b-2 and 10b-3 done as one slice (this commit); changed from
   the design: growth by section id with no byte-compare shortcut, `[*]`'s `ctx-size` saved larger
   dropped from "Done when" (no client writes `[*]`; the cascade pinned on a hand-edited one), the
   probe's 2 s reader grace.
11. **Snapshots per instance** (old 7). 12. **Tags** on the server profile (`[Server] Tags`) and on the instance (`Tags` in its `instances.ini`
    section), `SetInstanceTags` and `PUT /api/instances/{id}/tags`. Done when: each is saved and refused
    by the rule of (c); `Instances()` returns both lists; the shown `tags` are the union, profile first,
    deduplicated.
13. **`Instances()`**, `GET /api/instances` and `GET /api/node` (old 9); the GUI, the CLI and the bff's
    server document stop assuming `default`'s profile is named `default` and read it through
    `Instances()` ((g')), before slice 15 gives clients a way to switch it; with it the About versions
    in `GET /api/node`, `boot` in the list (decisions and "done when" after (g')).
14. **`CreateServerProfile`, `DeleteServerProfile`** and the bff's `GET`/`POST`/`DELETE /api/profiles/server`. Decisions and "done when" under "Slice 14's decisions" after (g'); backend only, the old route kept until 17.
15. **The bff's association routes**: `PUT .../profiles/server`, the model-profile routes under an
    instance, the pool rows' `assignments`, `restart`, resource refusals (old 10). The manager's
    `SetServerProfile` answers nothing about a restart: the route reads `Status` after the switch and
    answers `{running}`, true when the instance must be restarted to apply it. Decisions and "done
    when" under "Slice 15's decisions" before this list; backend only, the web UI in 17.
16. **`CreateInstance`, `RemoveInstance`**, the start refusal `instance-no-model-profiles`, and the bff's
    `POST` and `DELETE /api/instances` (old 11, 12): one round (cut at the client if too big). Decisions
    and "done when" under "Slice 16's decisions" before this list; backend only, the web UI in 17.
17. **The web UI** (the web UI session, designer's brief first), then **the estimate as a read** (old 13, 14).

Then the docs agent: AGENTS.md (the overview, "Key conventions" file names), "Through the manager",
`crates/bff/README.md`, `installer/AGENTS.md`, `docs/build-packaging.md`, and Part 1 of this page.

**Decided by the user (2026-11-17)** on the earlier version's two questions: the memory check refuses
anything over the full-GPU estimate, even with `fit` on or a CPU placement ((b) 2); every instance sees
all the node's GPUs and is checked alone against them (a per-instance `Devices` key waits until asked; asked and decided 2026-11-21: the server profile's
`Devices`, "Resources belong to the server profile").
On the revision's three questions (user, 2026-11-17): server profiles keep the file name
`server@<profile>.ini`; the CLI is `pai model-profile <verb>`; a server profile created from the web
starts from the defaults.

### Monitoring and log consultation (step 10 item 13d): accepted (user, 2026-11-21), approach (a)

The requirement (user, 2026-11-21, `PLAN.md` step 10 item 13d): the native GUI's HW Monitor streamed
to the web UI, a history chart of the same metrics, and a module that collects the metrics and routes
an administrator's log reads to the host that holds the log; logs stay on each host, read on demand,
no central collector yet. External tools welcome where they fit (OpenTelemetry named).

**What exists, and what the design keeps, moves or removes.**

- The sampler is `pai-app`'s `hwmon` (`crates/app/src/hwmon.rs`, `hwmon/linux.rs`, `hwmon/windows.rs`,
  `hwmon/sdk.rs`): one `Sampler::sample()` a second, needing no root on either system (the module
  header's tables): amdgpu sysfs (`gpu_busy_percent`, `mem_info_vram_*`, `mem_info_gtt_*`,
  `mem_busy_percent`), NVML loaded at runtime (busy, VRAM, memory activity, PCIe RX/TX, the
  throughput call measuring over 20 ms), `/proc/stat`, `/proc/meminfo`, `/sys/block/<disk>/stat`; on
  Windows PDH (`GPU Engine`, `GPU Adapter Memory`), D3DKMT, `GetSystemTimes`, `GetPerformanceInfo`,
  `IOCTL_DISK_PERFORMANCE`. It returns `Group`/`Bar`, already formatted text for the GUI, and the
  disk card follows one models directory. **Moved**: the readings (numbers with units, per device)
  go to a crate the manager can link; the GUI's formatting and peaks stay in `pai-app`. The manager
  cannot link `pai-app` today (it pulls `rusqlite`, `image`, a build script reading the llama.cpp
  clone: `crates/app/Cargo.toml`, `build.rs`).
- The manager already answers a hardware read: `Devices` (`service.rs` `devices`, gated by
  `authorize_quietly(.., Action::Control)`, the `As` form for the bff). Metrics follow that pattern.
- The bff (`crates/bff`) is tokio and axum, unprivileged, writes nothing, and its unit has
  `PrivateDevices=yes` (`xtask/src/linux/system_files.rs` `bff_unit`), which hides `/dev/nvidia*`
  from NVML. And in step 14 a node needs only `-core` and the engine, no bff (Part 2, "Who listens").
  So the bff cannot be the sampler; the node's collector must be in `-core`.
- Logs: the instance's journal on Linux (`llama.cpp@<id>.service`; readable by root and the groups
  `systemd-journal`, `adm`, `wheel`, [journalctl(1)](https://www.freedesktop.org/software/systemd/man/latest/journalctl.html));
  on Windows `%ProgramData%\llama.cpp\logs\llama-server@<id>.log` and `.previous.log`, which users
  already read (`AGENTS.md`, "Key conventions"). The bff's account is in none of those groups.
  **Kept**: logs stay where they are; nothing copies them.
- **Removed**: nothing.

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

#### Options

Licences and versions below are each project's GitHub record (checked 2026-11-21 with `gh api
repos/<repo>` and its latest release); sizes are the release archives' downloads.

**(a) The manager's own sampler, a small history store, a stream through the bff.**

- On a node: nothing new runs. A sampler thread in `pai-manager` (root, LocalSystem) calls the moved
  readings once a second into a ring in memory and folds them into the history tiers (below). The
  disk card follows the engine's default models folder only (user, 2026-11-21).
- Interface: three manager methods with their `As` forms, request and reply as every other one, so
  D-Bus, the pipe and step 14's mTLS link carry them unchanged: `Metrics(after: seq)` (the samples
  after a sequence number, from the ring; a gap says so), `MetricsHistory(from, to)` (the tier that
  fits the range, at most a bounded number of points), `ReadLog(instance, cursor, lines)` (below).
  The bff polls `MetricsAs` once a second with ONE task for all viewers and fans it out as
  server-sent events (`GET /api/node/metrics/stream`, axum's `sse`,
  [docs.rs](https://docs.rs/axum/latest/axum/response/sse/index.html)); the browser's `EventSource`
  reconnects by itself and sends `Last-Event-ID` ([HTML standard, server-sent events](https://html.spec.whatwg.org/multipage/server-sent-events.html)),
  which maps to `after`. SSE over WebSocket because the flow is one way, it is plain HTTP through the
  existing `Host` guard and session cookie, and it needs no new crate.
- Footprint: no process, account, port or package. The store: SQLite through `rusqlite` with
  `bundled`, already in the workspace (`crates/app/Cargo.toml`); SQLite is public domain
  ([sqlite.org/copyright](https://www.sqlite.org/copyright.html)). Fixed size (RRD-style tiers,
  below): about 1 MB whatever the uptime. The full estimate is "Resources of (a)" below.
- Linux and Windows: the sources exist and are tested in `pai-app`; on Windows they have run under a
  desktop user, never as LocalSystem in session 0 (a slice's check on the user's Windows build).
- Trust: the browser to the bff (session, a `pai` member); the bff to the manager (`MetricsAs`,
  `ReadLogAs`, the principal re-checked per call as every `As` verb); the manager reads sysfs, `/proc`,
  NVML, PDH and the journal itself. Cost: root now parses sysfs text and loads the NVIDIA library
  (`dlopen`) once a second; a panic in the sampler thread must not take the manager down (caught,
  the sampler restarted, readings missing until then). If that is judged too much, the sampler can
  later run as a child under the instance account (`private-ai`, groups `render video`) streaming
  lines to the manager; not proposed now (preference: simplest first, the sources need no root).
- Step 14: the director calls the same `MetricsAs`, `MetricsHistoryAs`, `ReadLogAs` on each node
  over the mTLS link (Part 2), the hub's bff under `/api/nodes/{node}/...`. History and logs stay on
  the node and are read on demand: the "log router" is the manager protocol itself. A central store,
  when wanted, is a later export (below), not a redesign.
- Test effort: low to moderate; the sources have tests; new are the ring, the fold, the store's
  pruning, three methods, the SSE route and its session ending.

**(b) OpenTelemetry.** Two separate pieces.

- (b1) The Rust SDK in the manager: metrics API, SDK and OTLP exporter **stable**, logs **stable** as a
  bridge (appenders for `log` and `tracing`, no new logging API), traces beta; latest
  `opentelemetry-0.33.1`, Apache-2.0 ([opentelemetry-rust README](https://github.com/open-telemetry/opentelemetry-rust)).
  It only emits: it gives the web UI neither a live stream nor history; something must receive and
  store. Worth it later as the export of (a).
- (b2) The Collector, a Go binary per node: `hostmetrics` (metrics **beta**, core and contrib, cpu,
  disk, filesystem, load, memory, network, paging on all systems; no GPU), `journald` (logs **alpha**,
  Linux only, runs `journalctl`, its user in `systemd-journal`;
  [README](https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/main/receiver/journaldreceiver/README.md)),
  `filelog` (logs beta, Windows supported with exceptions;
  [README](https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/main/receiver/filelogreceiver/README.md)),
  `windowsperfcounters` (contrib only). The distribution that has `journald` and
  `windowsperfcounters` is contrib: v0.165.0, 109 MiB `linux_amd64.tar.gz`, 97 MiB Windows MSI
  (core `otelcol` 45 MiB; [releases](https://github.com/open-telemetry/opentelemetry-collector-releases/releases)),
  Apache-2.0, with the licences of its Go dependencies to list for our packages (the rule in
  `installer/AGENTS.md`). On Linux still no amdgpu or NVML receiver in the tables above: the GPU
  half stays ours or another exporter. Plus a store: Prometheus 3.16.0 (108 MiB tarball, Apache-2.0,
  15 days by default, about 1 to 2 bytes a sample, [storage](https://prometheus.io/docs/prometheus/latest/storage/))
  or VictoriaMetrics 1.156.0 (Apache-2.0).
- Trust: a new service account per node, the collector's listeners and the store's HTTP API (bound to
  the loopback, or one more authenticated channel between machines beside step 14's mTLS); the log
  pipeline is push: it ships the journal somewhere continuously, the opposite of "read on demand", and
  needs a user in `systemd-journal` permanently. The on-demand read and the `pai` check would still
  be ours.
- Step 14: the natural central shape (every node exports OTLP to a central collector), at the cost of
  a second trust fabric to keep consistent with the manager's.

**(c) Prometheus-style exporters and a TSDB.** node_exporter 1.13.1 (Apache-2.0, 12 MiB, `drm` for
amdgpu busy, VRAM, GTT, off by default), windows_exporter 0.32.1 (MIT, 13 MiB MSI, `gpu` off by
default, Windows 10/11 21H2+ and Server 2016+, [README](https://github.com/prometheus-community/windows_exporter)),
for NVIDIA on Linux dcgm-exporter 4.9.0 (Apache-2.0, needs DCGM, Linux only), for AMD's own exporter
the Instinct-class list above; Prometheus or VictoriaMetrics to store and query. No logs (another
stack). Three to four HTTP listeners per node, each a separate package to install, update and
firewall; memory activity and NVIDIA PCIe throughput missing on Linux consumer cards; history by PromQL
from the bff. Step 14: Prometheus scrapes nodes over its own TLS, again a second trust fabric.

**(d) Other light agents.** Telegraf 1.40.3 (MIT, one Go agent with GPU inputs that shell out to
`rocm-smi` / `nvidia-smi`, Windows counters, its own outputs), Vector 0.62.0 (MPL-2.0, 55 MiB, host
metrics and journald sources, a pipeline not a store), Netdata 2.13.0 (GPL-3.0; amdgpu with GTT and
memory activity, NVIDIA; "under 5% of one CPU core and about 200 MB of RAM" by default,
[resource utilization](https://learn.netdata.cloud/docs/netdata-agent/resource-utilization)) with its
own dashboard and own access model beside our sign-in; a GPLv3 program can be bundled into the
framework's AGPL-3.0-or-later packages (AGPLv3 and GPLv3 section 13 let the two be combined,
https://www.gnu.org/licenses/agpl-3.0.html, https://www.gnu.org/licenses/gpl-3.0.html), its source
offered as GPLv3 requires; llama.cpp's MIT packages would carry the same source obligation. Each is a capable fit for an operator
who already runs it, none removes the need for (a)'s on-demand log read through the `pai` check.

#### Recommendation

**(a)**, with the readings' names and units chosen so a later export (b1's OTLP, or a Prometheus
text endpoint) is a mapping, not a redesign. Why: it is the only option that adds no process,
account, port or bundled Go binary per node, covers every bar the GUI has on both systems today,
keeps the one trust path (session, `As` method, the manager's `pai` check) for metrics and logs alike,
and rides step 14's mTLS link with no second fabric. The external stacks earn their cost when there
is a central store to feed; that requirement is explicitly not now.

**Who may do what.** Metrics: `control`, asked quietly, as `Devices` (hardware load is no secret, and
the GUI shows it to any desktop user). Logs: an administrator (a `pai` member) on the web, the
manager reading them as root; this widens Linux journal access from root and `systemd-journal`/`adm`/
`wheel` to `pai` for the instance units only: every `pai` member reads instance logs (user,
2026-11-21). Logs may hold request details; whether llama-server writes prompt text at its default
verbosity is unverified, which is part of why the read is admin-only.

**Fails closed.** `ReadLog` refuses an instance not in `instances.ini` before anything runs; on Linux
the manager runs `journalctl` with an argument vector it builds (no shell): `-u llama.cpp@<id>.service
-o json --no-pager -n <lines>` and `--after-cursor=<c>` when given (options as journalctl(1) above),
one at a time, with a timeout, lines and bytes capped under the 1 MiB frame; on Windows a byte-offset
cursor into the two files, read only, capped likewise. A sampler source that fails drops its readings,
never the sample; a store write that fails leaves a gap in history and the live stream runs on. The
SSE stream reads the session as a gate without moving its idle deadline (as the polled reads,
`crates/bff/README.md`) and closes when the session ends (sign-out, idle, the manager's refusal),
checked at each event. Bounds: one poller in the bff whatever the number of viewers, a cap on
concurrent streams per session, history replies capped in points.

**History: RRD-style tiers** (user, 2026-11-21: the resolution follows the range, about the same
number of points per chart, configurable). The live ring keeps 1 s samples for 15 minutes in memory
(the live view and an SSE catch-up, lost at a manager restart). History is a fixed set of tiers, each
a step and a retention, so a fixed number of buckets used as a ring (slot = time / step modulo the
count); each bucket holds, per series, min, average, max and the count of samples (0 is a gap, drawn
as one). The first tier folds the 1 s samples; each next tier folds whole buckets of the one before
(min of mins, max of maxes, the average weighted by count), which is exact only when each step is a
whole multiple of the previous one. Defaults, 720 points at each tier's full range:

| Tier | Step | Retention | Buckets |
| --- | --- | --- | --- |
| 1 | 5 s | 1 h | 720 |
| 2 | 20 s | 4 h | 720 |
| 3 | 2 min | 24 h | 720 |
| 4 | 15 min | 7 days | 672 |
| 5 | 1 h | 30 days | 720 |

(15 minutes, not the 14 that 720 points would give, so the 1 h step stays a whole multiple.) A query
`MetricsHistory(from, to)` takes the finest tier whose retention reaches back to `from`, and returns
its buckets in the range: 720 points when the range is a tier's retention, fewer for a range between
two (a 2 h range gets tier 2, 360 points); the bff never asks for more than the largest tier holds.

Configuration: `[Metrics] Tiers = 5s:1h, 20s:4h, 2m:24h, 15m:7d, 1h:30d` in a new manager file,
`/etc/private-ai/manager.ini` and `%ProgramData%\private-ai\config\manager.ini`, beside `bff.ini`,
written by the administrator by hand (no web edit in this step), read at the manager's start; no file
or no key means the defaults. Validation, in `pai-core` so a later editor shares it: 1 to 8 tiers;
steps whole seconds, ascending, each a whole multiple of the previous one; retentions ascending,
each a whole multiple of its step; 2 to 10 000 buckets per tier. A value that fails is refused with
its key in the manager's log, and the manager runs with the defaults: monitoring settings are no
security setting, and a typo must not stop instance management. A tier whose step or count changed
starts empty (its stored rows dropped, logged); unchanged tiers keep their data.

The store: SQLite, one table per tier keyed by slot, each row the bucket's start time and its values
for every series, overwritten in place, so the file does not grow; series are added by name as
devices appear. Writes are batched: one transaction a minute with the buckets that closed (at most
the last minute of data is lost in a crash), and one at a clean stop. Paths:
`/var/lib/private-ai-manager/metrics.db` (a new `StateDirectory=private-ai-manager`, mode 0700, not
`/var/lib/private-ai`, which is the instance user's home) and `%ProgramData%\private-ai\metrics\`
(inherits the root's protected DACL: the playbook's note on `MachineDataRoot`). An alternative to
SQLite is a fixed-size file of our own written at offsets: no dependency, but torn writes, checksums
and the schema change on a tier change become ours; SQLite is recommended (preference) for its
atomic commit.

**Resources of (a): estimates, none measured yet.** For the user's node (two amdgpu cards, no NVIDIA):
about 25 series (per GPU busy, VRAM, GTT, memory activity; CPU, I/O wait; RAM, cache, swap; disk read,
write, busy, wait).

| What | Estimate | Basis |
| --- | --- | --- |
| CPU per 1 s sample, Linux, amdgpu | well under 1 ms, so under 0.1% of one core | about 10 small sysfs files per GPU plus `/proc/stat`, `/proc/meminfo`, one `/sys/block/<disk>/stat`, each an open, read, close of a few hundred bytes |
| NVML, per NVIDIA GPU | over 40 ms of wall time per sample in the PCIe throughput calls (RX and TX, each measuring over 20 ms: the `hwmon.rs` header), the CPU share unknown; the other NVML calls cheap | the thread waits, so the sample's period must be kept by the clock, not by sleeping 1 s after each sample |
| PDH on Windows | a few ms per collect, unknown | one query for every adapter (`hwmon.rs` header) |
| Memory | live ring 900 samples x 25 values x 8 B = about 180 KB; tiers cached in memory 5 x about 720 x 25 x 4 values x 4 B = about 1.4 MB; under 2 MB in all | arithmetic |
| SQLite file | about 1.5 MB, fixed by the tiers (page overhead included), whatever the uptime | the arithmetic above |
| Disk writes | one commit a minute touching a few pages plus the WAL: of the order of 1 to 3 MiB an hour | estimate; writing every 5 s instead would be several times more, which is why commits are batched |
| Binary | `rusqlite` bundled adds SQLite's C library to `pai-manager` | not measured |

How to measure (a proposal): an example binary in the new crate, `cargo run -p pai-hwmon --example
sample-cost -- --samples 300`, that samples the real machine (reading only, no GPU load needed) and
prints per-sample wall time and CPU time (mean and 99th percentile, CPU from `getrusage` /
`GetProcessTimes`), split by source (sysfs and `/proc`, NVML, PDH), and its resident memory. It reads
real `/sys`, so it is not a test (tests never touch real systems: `AGENTS.md`); the user runs it, or an
agent with the user's go-ahead. The store's writes are measured in slice 3's test on a temp dir: a
simulated day of samples, then the file and WAL sizes and the bytes the process wrote
(`/proc/self/io` `write_bytes`) reported. **Slice 1 must report** the CPU time per sample (mean and
p99) on the user's node and on one NVIDIA machine if there is one, and the resident memory; slice 3
the file size and the bytes written per simulated hour. A number above the estimate by more than ten
times reopens the design.

**A dedicated monitoring crate** (the user asked whether to make one). Yes: `pai-hwmon`
(`crates/hwmon`), a library with the readings (numbers with units, per device, the Linux and Windows
sources, NVML), the live ring and the tier fold; no text, no formatting, no SQLite. The manager links
it with the store; `pai-config`'s HW window links it through `pai-app`, which keeps the formatting,
the peaks of the rate bars and the device checkboxes (`settings.ini` `HwMonitorHidden`). Why a crate
and not a `pai-core` module: `pai-core` is linked by `pai-bff` and `pai`, which would then compile the
samplers and their `windows-sys` features for nothing; why not leave it in `pai-app`: the manager
cannot link `pai-app`. What has to move with it: the readings use only a device's id (PCI address or
UUID); the GPU facts (`devices::PhysicalGpu`, `publish_gpus`, `sdk.rs`'s `--device` ids) stay in
`pai-app` unless slice 1 finds a reading that needs them. No reason against found beyond one more
crate in the workspace.

#### Slices

Test first, Linux first, the Windows halves type-checked; each a useful piece.

1. **Readings move.** `pai-hwmon` returns typed readings per device; `pai-app` formats them for the
   GUI as today. Done when: the GUI's hwmon tests pass unchanged, the readings come from a fake sysfs
   root (`/proc`, `/sys` rooted in a temp dir) with values and units pinned, and the `sample-cost`
   example's numbers above are reported.
2. **Live stream.** The manager's sampler and ring, `Metrics`/`MetricsAs`; the bff's poller and
   `GET /api/node/metrics/stream`; then the designer's brief and the live view. Done when: a fake
   source's samples arrive in order with their sequence; a reconnect with `Last-Event-ID` resumes
   without a duplicate and a gap is flagged; no session is 401 with the manager not asked; a refused
   principal ends the stream and the session; one poller serves two streams; a panicking source
   leaves the manager answering.
3. **History.** The tiers, `manager.ini` `[Metrics] Tiers` and its validation, the store,
   `MetricsHistory`/`As`, `GET /api/node/metrics/history`, the chart. Done when: simulated samples fold
   to the expected min, average, max and count in every tier, with gaps as count 0; slots wrap with no
   growth of the file; a range picks the documented tier (1 h tier 1, 2 h tier 2, 30 days tier 5);
   each validation rule refuses its case and the defaults apply; a changed tier starts empty and the
   others keep their rows; a store that cannot be written leaves the live stream running; the file
   size and the bytes written per simulated hour are reported.
4. **Log consultation.** `ReadLog`/`As`, `GET /api/instances/{id}/log`, the log view. Done when: an
   unknown instance is refused with no process spawned; the argument vector is exactly the one above
   (a fake runner); the cursor pages forward; caps hold; a non-`pai` principal is refused; the Windows
   reader pages across `.previous.log` and the current file.
5. Later, not now: an export (OTLP through b1, or a Prometheus endpoint) when a central store is
   wanted; the director's node-prefixed routes come with Part 2's slice 7.

**Open after this design:** the sampler as an unprivileged child (only if the review of slice 2 asks);
the manager's own action log in the log view; live log follow (polling the cursor is enough first);
a per-instance GPU attribution (which instance uses which card).

#### A future central log collector (not built in this step)

Asked by the user on 2026-11-21 so that today's choice does not block it. Logs stay on the hosts in
this step; this is the direction, judged now, built later (with or after Part 2).

| Piece | Choice | Source |
| --- | --- | --- |
| Common format | OTLP logs | VictoriaLogs ingests OpenTelemetry, Loki JSON, Elasticsearch bulk, journald export format and others ([data ingestion](https://docs.victoriametrics.com/victorialogs/data-ingestion/)) |
| Node agent, recommended | **Fluent Bit** v5.2.0, C, Apache-2.0 (GitHub record); Linux, macOS, Windows ([supported platforms](https://docs.fluentbit.io/manual/installation/supported-platforms)); `systemd` input reading the journal through libsystemd with a `_SYSTEMD_UNIT` filter and a cursor kept in its `DB` ([systemd input](https://docs.fluentbit.io/manual/pipeline/inputs/systemd)), `tail` for the Windows log files; OTLP out over HTTP (protobuf) or gRPC with `tls.crt_file`/`tls.key_file`/`tls.ca_file` ([OpenTelemetry output](https://docs.fluentbit.io/manual/pipeline/outputs/opentelemetry)) | as cited |
| Node agent, alternative | The OpenTelemetry Collector: one agent for metrics and logs only if metrics went OTel (option b), but its `journald` receiver is alpha, Linux only and shells out to `journalctl` (above), and contrib is 97 to 109 MiB | as cited |
| Central store | **VictoriaLogs** v1.54.0 single node, Apache-2.0 (GitHub record), 12 MiB `linux-amd64` archive, on the director's node; 7 days retention by default (`-retentionPeriod`), an optional disk cap; TLS and basic auth in the open binaries, **mTLS only in Enterprise** ([security](https://docs.victoriametrics.com/victorialogs/security-and-lb/), [flags](https://docs.victoriametrics.com/victorialogs/)) | as cited |
| Not chosen | Promtail: end of life on 2026-03-02, development moved to Grafana Alloy ([Promtail](https://grafana.com/docs/loki/latest/send-data/promtail/)). Loki: **AGPL-3.0** (GitHub record of `grafana/loki`, so the user's belief is confirmed), with Alloy (Apache-2.0) only if Grafana dashboards are wanted. Vector (MPL-2.0): valid, no gain over Fluent Bit here | as cited |

The trust boundary is the part to design then, not the tools: open VictoriaLogs cannot check a
client certificate, so it listens on the director's loopback only and the nodes reach it through
an ingest endpoint of the director that checks each node's pinned key (Part 2's identity, no
second fabric); the agent on each node is one more account reading the journal (Fluent Bit's user in
`systemd-journal`, read only, the same rule journalctl(1) states). Logs then leave the node
continuously, a change from "read on demand" the user approves when that step comes; the on-demand
`ReadLog` stays for a node that has no collector.

**What it changes now: nothing.** Option (a) leaves the logs where they are and in their native form
(journal fields, plain files), which is what Fluent Bit reads; the only care is that `ReadLog`'s
cursor stays the journal's own cursor on Linux, so the web view and a collector speak of the same
positions. Choosing OTel for metrics now (option b) would not make the log half easier: the
collector's journald receiver is the weakest piece. Not a decision for this step.

#### Decisions (user, 2026-11-21)

Approach (a): the manager's own sampler (`pai-hwmon`) and tiered store, an export (OTLP or
Prometheus) later; (b), (c) and (d) are not taken. The slices run in order: 1 readings move
(`pai-hwmon`, the `sample-cost` numbers reported), 2 live stream, 3 history, 4 log consultation;
5 (the export) waits until a central store is wanted. Also decided: history is RRD-style tiers with the resolution following the range
(5 s over 1 h, 20 s over 4 h, about 720 points), configurable (the tiers above); every `pai` member
reads instance logs; the disk card follows the engine's default models folder only.

### Resources belong to the server profile (step 10 item 13, "placement follows"): accepted (user, 2026-11-21)

**Decided by the user (2026-11-21)**, each the recommendation of (6) below: (1) option (a) of (3): the
GPUs in the server profile (`[Server] Devices` -> `--device`), the split weights and optional fixed
values (`n-gpu-layers`, `n-cpu-moe`, `fit-target`) in the model profile, `--fit` places the rest;
(2) a GPU is named by the probe's id (`ROCm0`), the bus id later only if ordinals move; (3) the memory
check counts only the GPUs of the instance's server profile (every GPU when `Devices` is unset): this
**replaces** the 2026-11-17 rule, confirmed 2026-11-20, that every instance is checked against every GPU
of the node ((b) 2 and G2's "Decided by the user" now read as superseded on this point); (4) RAM is
shown in the inventory, with no budget and no OS limit. The slices R1 to R5 of (5) run in order; the
drawn views (`docs/architecture/system.html`, "Saving a model profile, with the memory check") change
with R3, when the check does.

The user's words (2026-11-21, translated): "A bare model profile cannot know the GPU/CPU distribution
until it is applied to an instance. There is a server profile that associates the resources to use with
the profile, so a profile associated with that hardware has those resources. Maybe we also need to
profile the available hardware: GPU VRAM, RAM, GPU, CPU and the SDKs used?"

**What exists (read 2026-11-21 at bcac0a6).** A model profile (`models.ini` section) may carry `device`,
`split-mode`, `tensor-split` (the GD card, 3585c39, edits these three: `checks::WEB_MODEL_PROFILE_KEYS`),
`n-gpu-layers`, `fit`, `fit-target` (web, Hardware card) and `n-cpu-moe`, `override-tensor` (not on the
web). A server profile (`server@<p>.ini` `[Server]`, `ServerConfig`) already carries two resources:
`Threads` and `ThreadsBatch` (`-t`, `--threads-batch` on the router's argv, `launch::server_args`), and
`ModelsMemoryMargin`. The memory check ((b) 2) compares the full-GPU estimate of one model profile with
every GPU of the node (user, 2026-11-17 and 2026-11-20: "a per-instance `Devices` key waits until
asked"; it is asked now). The node's GPUs are the manager's probe (`Devices()`, G2); the installed engine
and runtime versions are the `versions/` files the bff reads (`GET /api/node`, slice 13); the bff takes
the thread limit of the server form from its own `available_parallelism` (`bff/src/server.rs` 104),
which is only right while the bff and the node are one machine; `pai-app`'s `hwmon::system_ram` reads
`MemTotal` (moving to `pai-hwmon` in 13d slice 1).

**Facts the design rests on** (llama.cpp v1.0.0, `build/linux/llama.cpp`, read 2026-11-21):

1. *The router's own argv wins over every model profile.* `load_models` cascades `[*]` into each section,
   then overlays the router's command-line options on every model's preset (`preset.merge(base_preset)`,
   `tools/server/server-models.cpp` 791-795; `common_preset::merge` overwrites, `common/preset.cpp` 136).
   Only the reserved options are dropped first (`unset_reserved_args`, 285-302: models dir, max, margin,
   preset, keys, TLS, connect; not `device`, `threads`, `tensor-split`). So a flag the server profile
   puts on the router's argv is the value of that option in every child, whatever a model profile says.
   That is already true today for `Threads`.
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

What the node holds, one read: the GPUs (`id` as `device` takes it, `name`, `backend`, `totalMib`,
`freeMib` at `probedAt`: G2's rows, unchanged), `ramMib` (total physical memory), `cpuThreads` (logical
CPUs the manager may use: `std::thread::available_parallelism`,
https://doc.rust-lang.org/std/thread/fn.available_parallelism.html) and the installed engine and
runtimes (the `versions/` files, slice 13). The backends the engine can load are the distinct
`backend` values of the GPU rows: no second source.

- **Where from.** The manager, not the bff: across machines (Part 2) only the node's manager sees its
  hardware, and on one machine the bff's `PrivateDevices=yes` hides the GPUs anyway. `Devices()` /
  `DevicesAs()` gain `ram_mib` and `cpu_threads` (D-Bus `(t, a(ssstt), t, u)`, pipe fields of the same
  names; additive, the protocol then 3 and in no release); RAM from `hwmon::system_ram` once 13d slice 1 has
  moved it to `pai-hwmon` (the manager links it), else a reader of `MemTotal` (proc_meminfo(5)) and
  `GlobalMemoryStatusEx` (Microsoft Learn) in `pai-core`. The versions stay the bff's file read (the
  files are world-readable and per node; across machines they join the same reply in step 14).
- **The bff.** `GET /api/node/devices` gains `ramMib` and `cpuThreads` (same gate, same deadline); the
  server documents' `limits.Threads` and the save's cap stay on the bff's own count (amended at the R1
  review, 2026-11-21: `Devices()` runs the probe, up to 30 s, which the 5 s document read cannot carry);
  the Server form's thread fields read `cpuThreads` from this route in R5. Open note: design (2) keeps a
  `Threads` above `cpuThreads` legal, so the save's bff-count cap is to be relaxed later, not in R1.
- **Stable identity.** Options: (i) the ggml name (`ROCm0`), as the probe and `device` already use; free,
  but an ordinal can move when a runtime is missing (the "ROCm availability" note in
  `crates/app/src/devices.rs`) or a card is added; (ii) the PCI bus id, which needs a llama.cpp patch
  printing `device_id` in `--list-devices` (fact 5; one line, a candidate upstream PR) and a resolve
  step from bus id to the current name at every launch (the instance's `run-instance` cannot ask the
  manager's probe on Linux: it execs llama-server). **Recommended: (i) now**, shown with the card's
  name and size, (ii) when a moved ordinal is seen on a real node; fact 2 makes (i) fail closed.
- **Step 14.** The director reads each node's inventory through the same method over its transport
  and caches it per node; a server profile names devices of its own node only (profiles are per node and
  per engine), so nothing crosses nodes.

#### (2) The server profile's resource set

| Key in `[Server]` | Values | Maps to | Absent |
| --- | --- | --- | --- |
| `Devices` (new) | an ordered list of probe ids (`ROCm0,ROCm1`), or `none` (CPU only) | the router's `--device` (fact 1: wins over every model profile's `device`) | no flag: every GPU of the node, as today |
| `Threads`, `ThreadsBatch` (exist) | counts | `-t`, `--threads-batch` (already) | llama.cpp's default |
| `ModelsMemoryMargin` (exists) | MiB per device | `--models-memory-margin` | 0 |
| RAM budget | not now (decision 4) | | |
| Backend | not a key: the backend is in each id | | |

- **Validation at a save** (`checks.rs`, one refusal per rule, keyed): `Devices` by G1's `device_list`
  rule (no spaces, no CPU, `none` alone; key `device-bad-name` `[Devices, entry]`, already in both
  strings files). Not judged against the probe, for G1's reason (a card can vanish for a while and must
  not block saving other keys); the web UI flags an id the inventory lacks, and the instance then does
  not start (fact 2). Mixed backends (`ROCm0,Vulkan1`) stay a warning, the UI's, as in the GUI. A
  `Threads` above `cpuThreads` stays legal (llama.cpp takes it); the form's limit already caps it.
- **Who writes it**: `configure` (the server profile save, unchanged path: `render_for`, so `Devices`
  becomes a `ServerConfig` field or a save drops it). The value reaches llama-server as one argv entry
  (`Command::arg`, no shell), so the content rule is about llama.cpp's parse, not injection.

#### (3) The model profile's placement keys

| Option | What the model profile keeps | Cost | Risk |
| --- | --- | --- | --- |
| **(a) Intent in the model profile, devices in the server profile, placement by llama.cpp** | `split-mode`, `tensor-split` as positional weights over the server profile's `Devices` (fact 4), `n-gpu-layers`, `n-cpu-moe`, `fit-target` as optional pins; unset ones derived by `--fit` at load (fact 3) | one key and one flag (`Devices` -> `--device`); the render stays a byte copy; the memory check reads the pair | a profile tuned with pins for two cards keeps them on one card (an `n-cpu-moe` too low fails at load: the launch fails, as a bad pin does today); the cure is a second model profile for that hardware |
| (b) Per-assignment overrides | the same, plus placement per (instance, model profile) in `assignments.ini` values or a new file, injected into the render | a value grammar for assignments, a render that edits sections, new routes and a new card | the most precise; the tuning (optimize-preset) is then per pair, which the pool was meant to avoid |
| (c) Placement keys move to the server profile | nothing | the keys go on the router's argv | one `n-cpu-moe` or `tensor-split` for every model of an instance of N models: wrong for all but one; fits Strata's one model per server (13c) only |

**Recommended: (a)**, (b) only when a pinned profile is wanted on two different server profiles at once
(nothing needs it today). Under (a) the manager derives nothing itself: it passes `--device`, and
llama.cpp fits the rest.

**The memory estimate per (server profile, model profile) pair.** `needed` unchanged (the full-GPU
estimate of the model profile, (b) 2). `available` becomes the sum, over the cards the instance's
server profile names in `Devices`, of total less `GPU_RESERVE` (one card seen by two backends counted
once, as `gpu_pool`); `Devices` absent: every card, as today; `none`, or no named id in the probe:
skipped, as for a CPU-only node or a failed probe. Judged where it is today (model profile write,
assignment), plus two places where `available` can shrink: a save of a server profile in use that
changes `Devices`, and `SetServerProfile`; there a profile in the instance's render is refused when it
fits today's `available` and not the new one (the growth rule turned round: never re-judge what was
already over). Refusal `model-profile-over-memory` `[profile, instance, needed, available]`, unchanged.
This replaces the user's 2026-11-17 and 2026-11-20 rule "every GPU of the node" (decision 3). The read
(j) 9 becomes the instance's model profile rows with `needMiB` and the reply's `availableMiB` from the
pair; a bare model profile shows `needMiB` only.

#### (4) The GD card, brief 16 and the files in place

- **The GD card** (fe brief 14, built): `device` leaves the model profile page: the key moves from
  `WEB_MODEL_PROFILE_KEYS` back to `MODEL_PROFILE_KEYS_NOT_ON_WEB`; the order and the per-GPU list move
  to the server profile. The card keeps `split-mode` and the weights, as positions ("1st GPU, 2nd
  GPU") with a note that they apply to the GPUs of the server profile each instance uses, and, when the
  model profile is assigned, the names of those GPUs per instance (read from the server profiles; no
  new route). The free-memory line moves with the GPU list.
- **Brief 16.** 17a moves the Server form as it is (not blocked). A new sub-slice after 17a, the
  server profile's **GPUs** card: pick and order probe ids (the GD card's Move up / Move down reused),
  "All GPUs" (absent) and "None, CPU only" (`none`), each card's name, size and free memory as of
  `probedAt`, an id the inventory lacks flagged; the thread fields read `cpuThreads`. The designer's
  brief first.
- **The GUI and `pai`** keep editing a model profile's `device` (macOS runs llama-server itself, with no
  server profile pool); under the manager that `device` applies only while the server profile leaves
  `Devices` unset (fact 1). Whether the GUI gains the `Devices` field is a later step.
- **Existing files** (pre-release, no migration code): every key stays where it is and keeps its
  meaning. A server profile without `Devices` behaves exactly as today; a model profile's `device`,
  `tensor-split`, `n-gpu-layers`, `n-cpu-moe` still reach llama-server, `device` only until its server
  profile sets `Devices`. Nothing is moved or rewritten.

#### (5) Slices (each test first; Linux, the Windows code type-checked)

1. **R1 inventory** (`pai-core`, `pai-manager`, `pai-bff`): `Devices()` gains `ram_mib` and
   `cpu_threads`; the route gains `ramMib`, `cpuThreads`. Done when: a fake answer gives both fields on
   D-Bus and the pipe and in the route; neither server document read (instance, pool profile) calls
   `Devices()`, so their `limits.Threads` stays the bff's own count (amended at review, see (1)).
   *As built (2026-11-21, reviewed):* `pai_core::host` reads `MemTotal` / `GlobalMemoryStatusEx` and
   `available_parallelism`, 0 for no figure (`crates/core/src/host.rs`); the manager answers both
   whatever the probe did (`ProbedGpus::devices`, `service.rs`), D-Bus `(ta(ssstt)tu)`, pipe `ram_mib`,
   `cpu_threads` (a reply missing either is refused); the route adds `ramMib`, `cpuThreads`
   (`bff/src/node.rs`); the document reads ask no `devices` (test
   `the_document_reads_ask_the_manager_no_devices`). RAM is read in `pai-core`, not `pai-hwmon`.
2. **R2 `Devices`** (`pai-core`, `pai-bff`): the `ServerConfig` field, `render_for`, `launch::server_args`
   adds `--device <value>` (absent: no flag; `none`: `--device none`), the save refuses by
   `device_list`, the bff's server document carries it. Done when: the argv pins all three cases; a
   save of `ROCm0, ROCm1` is 422 `device-bad-name` naming `Devices`; a save of another key keeps
   `Devices`.
   *As built (2026-11-21, reviewed):* `ServerConfig::devices`, loaded blank-as-unset and rendered as a
   `Devices = ` line only when set (`crates/core/src/server_cfg.rs`); `launch::server_args` pushes
   `--device` and the value as two argv entries only when set, `none` passed as is (`launch.rs` 104-107);
   the rule is `checks::device_list`, shape only, in the manager's write (`checks::server_file`) and the
   bff's save (`server_cfg::check`); the bff's document and both save routes carry `Devices`. The GUI's
   Server tab carries it as a hidden form field and `pai server set` keeps it, so neither save drops it;
   `pai server show` has no `Devices` row yet. Since the GUI shares `server_args`, a `Devices` in a
   per-user `server.ini` (macOS) would also reach the configurator's own llama-server.
3. **R3 the pair check** (`pai-manager`): `available` from `Devices`; the two new judging points. Done
   when: a profile that fits two cards is refused at a switch to a one-card server profile and at a save
   narrowing `Devices`, nothing written; a profile already over is not re-judged; `none` and an
   unknown id skip.
   *As built (2026-11-21, reviewed):* `available` is `pai_core::devices::devices_usable` (`devices.rs`
   264): the sum of `usable()` over the cards `Devices` names, every card when unset, 0 for `none` or
   ids the probe knows none of (0 skips, as a node with no card); the existing check reads it through
   `instance_devices` (`service.rs` 2050, 2625). The two new points (`check_shrink_memory_of`, 2333)
   refuse only a model profile that fits today's cards and not the new ones: `set_server_profile`
   (1320) and a save of an in-use server profile whose `Devices` changed (`check_contents`, 2187); a
   save that keeps `Devices` judges nothing. Pinned by `manager_pair_memory_check_e2e` (R3-PIN-1..9).
   Drawn in `docs/architecture/system.html`.
4. **R4 keys and the read** (`pai-core`, `pai-bff`): `device` back to the not-on-web list (the pin test
   in `pai-app` green); the instance's model profile rows gain `needMiB`, the reply `availableMiB`.
5. **R5 web UI** (designer's brief first): the server profile's GPUs card; the GD card without the
   device list; the thread fields capped at `cpuThreads` of `GET /api/node/devices`.

Later, each when asked: the bus-id patch ((1) option ii), a RAM budget (decision 4), per-assignment
overrides ((3) b), CPU pinning between instances (`--cpu-mask`, `common/arg.cpp` 1508).

**Security.** No new boundary: the inventory rides `Devices`/`DevicesAs` (the quiet `control` check,
the `As` gate for the bff); `Devices` is written under `configure` as every server key. A `pai` member
can already name any device in a model profile; naming it in a server profile adds only that it
applies to every model of the instance. A wrong id fails the instance's start, never the manager. The
RAM and CPU counts are read by root and given only to callers the gate admits.

#### (6) Decisions for the user (recommendation first)

1. **Where placement lives**: (a) devices in the server profile, split weights and optional pins in the
   model profile, llama.cpp `--fit` derives the rest; (b) per-assignment overrides; (c) all placement
   keys in the server profile.
2. **How a server profile names a GPU**: the probe's name (`ROCm0`) now, the bus id later if ordinals
   move; or the PCI bus id now (a llama.cpp patch and a resolve step at launch).
3. **The memory check counts**: only the GPUs of the instance's server profile (every GPU when
   `Devices` is unset); or every GPU of the node, as decided on 2026-11-17.
4. **RAM**: shown in the inventory, no budget yet; or a budget the check reads (allowing a CPU share and
   relaxing the strict full-GPU rule); or a limit the OS enforces (`MemoryMax=`, a job object).

### Layers, MoE and tensor placement on the web model profile page (step 10, 2g and 2j): accepted (user, 2026-11-21)

**Decided by the user (2026-11-21)**, see (5): 1. the sliders read the saved `model`; 2. an `hf-repo` not
yet downloaded gives no layer facts now (the remote header read waits for M1/M2); 3. **not** the
recommendation: the manager **refuses** a model profile whose `override-tensor`, `device-draft` or
`mmproj-device` names a GPU outside its instance's server profile `Devices` ((3) "The device bound");
4. `moe-cache-mib` later, with its floor.

The requirement (`PLAN.md`, order of 2026-11-21): after C2 and before slice 17, the web model profile page
gets the GUI's per-GPU layer sliders (2g, which need the model's layer count), the Draft device and
Vision GPU lists from the probed GPUs, and tensor placement, `override-tensor` (2j). This section is the
backend; the designer's briefs follow it.

**What exists (read 2026-11-21 at c0dac10).**

- *The GUI's sliders are not a key of their own.* `pai-app` `gpu_split.rs` (module header, `Layout`,
  `block_counts`, `set_blocks`): the per-GPU slider edits the **`tensor-split` weights as block counts**.
  llama.cpp cuts `block_count + 1` positions (every block plus the output layer) by the normalized
  weights; under partial offload the first `positions - n-gpu-layers` go to the CPU and the split runs
  over the rest (`Layout::new(n_layer_all, n_gpu_layers)`, `n_gpu_layers` negative = all). A weight
  vector summing to `Layout.count` IS the per-device count, so `set_blocks` stores the counts as the
  weights (one slider up, the later rows give it back first). The view is per split mode: blocks only
  under `layer`; `row` and `tensor` edit ratios; `none` keeps the head row. With no model read
  (`Layout` is `None`) the table falls back to raw weights. The GUI reads `block_count`, `expert_count`,
  `expert_used` from the header (`gguf.rs` `ModelInfo`, `models_tab.rs` 1196-1199); its "GPU layers"
  and "MoE CPU layers" sliders run `0..=block_count` (`state.slint` 346, `models_page.slint` 483, 494),
  the MoE one usable only on a MoE model.
- *`override-tensor`* (`pai-app` `tensor_override.rs`): rules `<regex>=<buffer type>` joined by `,`; the
  GUI's table builds them from canned kinds (`KINDS`, a layer range written as `blk\.(10|11)...`) or a
  custom regex with `,` and `=` stripped (`sanitize_pattern`), the device from a dropdown of probed ids
  plus `CPU`, unknown ids kept as `(custom)`; its picker and coverage lines read the model's tensor list
  (`gguf::read_tensors`, through ggml). The shared rule today is `checks::override_tensor`: every rule has
  a pattern and a device (`override-no-pattern` `[n]`, `override-no-device` `[n, pattern]`), plus the `;`/`#`
  rule of `MODEL_PROFILE_TEXT_KEYS`.
- *Keys on the web* (`checks.rs` 263-361): `tensor-split`, `split-mode`, `device`, `n-gpu-layers`,
  `device-draft`, `mmproj-device`, `mmproj-offload` are already in `WEB_MODEL_PROFILE_KEYS`;
  `n-cpu-moe`, `moe-cache-mib`, `override-tensor` (and the file picks) are in
  `MODEL_PROFILE_KEYS_NOT_ON_WEB`. `n-cpu-moe` has no value rule (not in `MODEL_PROFILE_INT_KEYS`).
- *Reading a model as root already happens*: the memory check resolves a profile's `model` (own key,
  else the pool's `[*]`; absolute, else against the instances' working directory, which is node-wide:
  `launch::instance_current_dir`) and reads every shard's header with `gguf_shape::local_shape`
  (regular files only, header capped at `MAX_HEADER`), skipping a profile with a `FETCH_KEYS` key
  (`service.rs` `estimated_of`, 2656). `Shape` has `layers` (from `blk.N.` tensor names) and `moe`, not
  the header's `block_count` or expert counts; `Header.tensors` and `tensor_bytes` give every tensor's
  name and size with no ggml.
- *The bff cannot read the model*: `ProtectHome=yes`, and a `model` path may be anywhere (relative to
  the instances' directory, under `/var/lib/private-ai`, 0750 for its data root); across machines
  (Part 2) only the node sees its files. So the manager reads, as M3's `ModelFilesAs` does.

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
   GPU outside the server profile's `Devices`; the memory check (R3) counts only `Devices`. A pattern
   with a leading space (`a=CPU, b=ROCm0`) matches no tensor name and does nothing, silently.

#### (1) The model facts: a manager read (`ModelInfo` / `ModelInfoAs`)

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. The manager reads the saved profile's model**, by profile id | one method on D-Bus and the pipe, one bff route; reuses `estimated_of`'s resolution | root parses a header at a path a `pai` member wrote: already true of the memory check | **Recommended** |
| B. The manager reads a path the page sends (the unsaved form value) | the same plus a path rule (only under `paths::models_dir()`, canonicalized) | a probe of file names under that folder; a second resolution rule | later, with the M4 `model` picker, if the saved value proves too slow a loop |
| C. The bff reads the file | none on the manager | cannot: `ProtectHome`, and no access across machines | rejected |

**The method.** `ModelInfo(profile)` / `ModelInfoAs(principal, profile)`, the gate of reading
`models.ini` (`control` asked quietly; the `As` form for the bff's account and a current `pai` member;
refused with nothing read). The manager finds the section in `models.ini`, else `models.ini.disabled`
(a switched-off profile has sliders too); none, or `*`: keyed `Refusal` `no-model-profile-named` `[id]`
(already in `checks.rs` and both strings files). It resolves `model` exactly as `estimated_of` does (one
helper shared by both, so the sliders and the memory check read the same file). Outcomes, all a
success of the call:

| Case | Reply |
| --- | --- |
| a `FETCH_KEYS` key (`hf-repo`, `model-url`, `docker-repo`) in the section | `info` null, `reason` `model-info-fetched` `[key]`; nothing read |
| no `model` | `info` null, `reason` `model-profile-no-model` `[id]` (existing key) |
| the path (or a shard) does not exist | `info` null, `reason` `model-info-missing` `[path]` |
| not a regular file, not a GGUF, cut short, over 256 shards | `info` null, `reason` `model-info-unreadable` `[path]`; never the reader's text, so no byte of a non-GGUF file reaches the reply |
| read | `info` = `{blockCount, moe, expertCount, expertUsed}` |

`blockCount` is `<arch>.block_count`, else the number of `blk.N` blocks the tensors name (a new
`Shape.block_count`, read in `shape_of`); `moe` is `Shape.moe` (routed-expert tensors); `expertCount`
and `expertUsed` are `<arch>.expert_count` and `<arch>.expert_used_count`, 0 when absent (what the
GUI's `ModelInfo` reads). In 2j the reply gains `tensors`: `[{name, bytes}]` from `tensor_bytes` over
every shard, each shard's tensors in data-offset order (`tensor_bytes`), shard after shard, cut at the
first row that would pass either bound, then `tensorsTruncated: true`: 20 000 rows
(`gguf_shape::MAX_TENSOR_ROWS`, the one constant; `client.rs` uses it, no copy), and 917 504 bytes
(896 KiB, `gguf_shape::MAX_TENSOR_LIST_BYTES`) of the rows' JSON, each row counted as
`serde_json::to_string(&{"name","bytes"}).len() + 1`. The byte bound exists because the pipe's
`MAX_FRAME` is 1 MiB (`client/pipe.rs`) and a GGUF tensor name has no length bound in our reader (and
JSON escaping can grow it): the cut is in `pai-core` `tensor_rows`, so both transports answer the same
list, and the reply's other fields keep 128 KiB under the frame. Raising the frame was rejected: it
bounds what either side must buffer from the other. D-Bus and pipe carry
the same fields (`model` the resolved absolute path, `info`, `reason` as `{key, args}`); additive while
the protocol is in no release. As built (L1, reviewed 2026-11-22): `model` is set only with `info`; every `reason` row answers `model`
null (the path, when there is one, is the reason's arg); the pipe spells the counts in its snake_case
(`block_count`, `expert_count`, `expert_used`), the bus as `(s, (b has_info, t, b, t, t), (s, as))`
with the empty string for null; the bff's JSON is camelCase.

**The `hf-repo` profile not yet downloaded.** (i) **Recommended now**: no facts (`model-info-fetched`);
the page shows raw weights and plain number fields, as the GUI does with no model read. (ii) After M1 and
M2: the bff reads the repo's remote header by HTTP range through M1's fixed-endpoint curl profile
(`pai-app` `hf_fit` already does this for the GUI), so the facts come from huggingface.co; a later
slice, only if asked. (iii) Finding the downloaded file in llama.cpp's cache layout under
`paths::models_dir()`: rejected, the layout is llama.cpp's and moves between releases.

**The bff route.** `GET /api/profiles/model/{id}/model-info` behind a session, the manager asked as the
signed-in user (`ModelInfoAs`), on `MANAGER_TIMEOUT`; answers
`{"model":"/abs/x.gguf"|null,"info":{"blockCount":64,"moe":true,"expertCount":128,"expertUsed":8}|null,"reason":{"key":"…","args":[…]}|null}`
(2j adds `tensors`, `tensorsTruncated` inside `info`). Failures as every `As` read: 401 `session-*`, 403
and a refusal ending the session, 404 `no-model-profile-named` (any other keyed refusal 422), 503 `client-unavailable` for no manager
and for the deadline alike (the shared `read_answer` rule of the bff's `As` reads, no 504 split: a read
changes nothing, so an unknown outcome needs no own code), 502 `client-other`. It moves the idle deadline like any user read (it is asked on open and after a save that
changes `model`, not polled).

**Bounds and caching.** The header read is `local_shape`'s (8 MiB first read, `MAX_HEADER` cap per
shard) with a 256-shard cap; no cache in the manager or the bff (one read per page open or `model`
save; a `(path, size, mtime)` cache waits until a measured page is slow). Several concurrent reads are
bounded by the bff's existing per-session handling; nothing new.

#### (2) 2g: the keys and how the sliders map

- **Per-GPU layer sliders write `tensor-split`**, already a web key: the weights are the block counts
  of `gpu_split::Layout` under `split-mode` `layer` (absent = `layer`), exactly as the GUI stores them;
  under `row` and `tensor` the page edits ratios, under `none` nothing. The fe reimplements `Layout`,
  `block_counts` and `set_blocks` (pure arithmetic; the fe cannot link `pai-app`), pinned by the test
  vectors of `gpu_split.rs`'s unit tests copied into the fe's tests. No server rule changes: any weight
  list `tensor_split` accepts stays legal, and a hand-written ratio shows as its block counts.
- **`n-gpu-layers`** (web already): the slider `0..=blockCount`, "auto" = key absent, as the GUI.
- **`n-cpu-moe` moves to `WEB_MODEL_PROFILE_KEYS`** with a value rule: `("n-cpu-moe", 0..=4096)` in
  `MODEL_PROFILE_INT_KEYS` (fact 1: below 0 never loads; 4096 is `shape_of`'s block cap, so no real model
  is refused and a huge loop is). The slider shows only when `info.moe`; "auto" = absent.
- **`moe-cache-mib` stays off the web**: the GUI refuses a value under its floor (`moe_cache::floor`,
  `pai-app`), which needs the tensors and that code in `pai-core`; it comes with 2j's tensor list or
  later (decision 4).
- **Draft device and Vision GPU lists**: no backend change. `device-draft` and `mmproj-device` are web
  keys with `checks::device_list`; the lists come from `GET /api/node/devices` (G2), each id as the probe
  prints it, an id the probe lacks kept and flagged (G1's rule), `none` offered for `mmproj-device`.
- **With R4/R5 (after slice 17)**: `device` leaves the page; the slider rows become positions over the
  server profile's `Devices` (fact 4 of "Resources belong to the server profile"); the arithmetic is
  unchanged, so 2g is not redone.

#### (3) 2j: `override-tensor` on the web

- **The key moves to `WEB_MODEL_PROFILE_KEYS`**; the body carries the INI value (rules joined by `,`, no
  spaces), built by the page as the GUI's `render` does. The canned kinds: the fe keeps its own copy of
  `KINDS` (id, pattern, block suffix; llama.cpp regex constants that change with llama.cpp only), and an
  unknown pattern reads as custom, so a drift never rewrites a rule. Option B, serving `KINDS` from
  `pai-core`, costs a move and a route for a dozen constants: not now.
- **Value rules added to `checks::override_tensor`** (shape only, never against the probe, for G1's
  reason), each keyed:
  - `override-tensor-space` `[n]`: a rule whose pattern or device has a leading or trailing space
    (fact 3: the device then never matches; fact 4: the pattern matches nothing);
  - `override-bad-device` `[n, device]`: a device that is not `[A-Za-z0-9_]+`, or is `cpu` in another
    case than `CPU` (exact match, fact 3).
  Both run only when the key's line changed, through the same `known_key_line` exemption as
  `comment_markers` (decision c1): a hand-written value already in the file never blocks saving other
  keys of the section. The existing two rules keep running on the value. `pai-app`'s local
  pre-checks (`validate_for_save`, `tensor_override::validate`) pass `changed = false`: the GUI's
  table trims the device and sanitizes the pattern, and the manager still judges every write.
- **Not judged**: the regex itself. Rust's `regex` crate is not ECMAScript (`std::regex`), so it would
  refuse some patterns llama.cpp takes and pass some it throws on; a bad pattern fails the model's load
  in the instance, never the manager.
- **The tensor list** for the picker and the coverage lines is `info.tensors` of (1), read by
  `pai-core` (`tensor_bytes`), not ggml.
- **The device bound** (fact 4, decision 3). Refusal `model-profile-device-outside`
  `[profile, instance, key, device]` (`ManagerError::Invalid`, a keyed `checks::Refusal`, both strings
  files). The devices a model profile names: each entry of `device-draft` and `mmproj-device` (the
  section's value, else `[*]`'s, as llama.cpp cascades), and the device of each `override-tensor` rule;
  `CPU` and `none` name no GPU. An `-ot` right-hand side is a buffer-type name, but llama.cpp v1.0.0
  offers only each device's own buffer type, named as the device (`CUDA0`, `ROCm0`, `Vulkan0`, `CPU`),
  and refuses any other name, host buffers such as `CUDA_Host` included (`common/arg.cpp`
  `parse_tensor_buffer_overrides`: `buft_list` from `ggml_backend_dev_buffer_type`, "unknown buffer
  type"), so judging it as a device is right: a name outside `Devices` is refused, failing closed on a
  value the engine would refuse anyway. Compared case-insensitively with the entries of the instance's server
  profile `Devices` (`ggml_backend_dev_by_name` matches so; an `-ot` device in the wrong case is
  `override-bad-device`'s or the load's). `Devices` unset: every GPU, nothing refused; `Devices = none`:
  any GPU named is outside. Not judged against the probe (a vanished card is the launch's, G1). The
  `device` key itself is not judged: the router's `--device` beats it (fact 1 of "Resources belong to
  the server profile"). Judged where R3's memory check is, on the same render rule (`pai_core::assign`,
  every instance where the profile is in effect, the first offending instance in id order named):
  a model profile write (`check_contents` and `set_model_profile`, rendering from the new record text),
  an assignment, and the two shrinking points, `SetServerProfile` and a save of an in-use server profile
  that changes `Devices`, where, as in R3, only a profile that passes the old set and fails the new one
  is refused (never re-judge what was already outside). One function in `pai-core` (`checks.rs`,
  `devices_outside(section, devices) -> Option<(key, device)>`), called from the manager's existing
  R3 points; the bff relays the 422 as every refusal. The page still flags such a GPU before the save.

#### (4) Slices (each test first; Linux, the Windows code type-checked)

1. **L1 `ModelInfo` in the manager** (`pai-core`, `pai-manager`): `Shape.block_count`, the shared
   resolution helper, the method on D-Bus, the pipe and `ManagerClient`. Done when, on fixture GGUFs
   (`gguf_declared`): an absolute and a relative `model` give `blockCount`, `moe`, the expert counts;
   a switched-off profile is answered; `hf-repo` gives `model-info-fetched` and opens no file (a path
   that does not exist beside it still answers fetched); a missing file and a missing shard give
   `model-info-missing`; a non-GGUF text file gives `model-info-unreadable` with none of its bytes in the
   reply; an unknown id and `*` are `no-model-profile-named`; a non-`pai` principal is refused with
   nothing read; `estimated_of` still passes its tests through the shared helper.
2. **L2 the route** (`pai-bff`): `GET /api/profiles/model/{id}/model-info`. Done when, on a fake manager:
   no session is 401 and asks nothing; the three shapes of the reply are relayed; a 404 and a session
   ending refusal map as other `As` reads; `crates/bff/README.md`'s route table names it (docs agent).
3. **L3 `n-cpu-moe` on the web** (`pai-core`, `pai-bff`): the key move and its range. Done when: the
   `pai-app` pin test of the two lists is green; a body with `n-cpu-moe = -1` or `4097` is 422 with the
   range key naming `n-cpu-moe`, nothing written; `24` saves.
3b. **L4 the device bound for `device-draft` and `mmproj-device`** (`pai-core`, `pai-manager`):
   `devices_outside` and its calls at R3's points. Done when, on an instance whose server profile has
   `Devices = ROCm0`: a model profile save with `device-draft = ROCm1` is 422
   `model-profile-device-outside` `[p, inst, device-draft, ROCm1]`, nothing written; `rocm0`, `none`
   (`mmproj-device`) and an unassigned profile save; the same refusal at an assignment, at a
   `SetServerProfile` to a `Devices = ROCm0` profile and at a save narrowing `ROCm0,ROCm1` to `ROCm0`
   when the profile names `ROCm1`; a profile already outside before the narrowing is not re-judged;
   `Devices` unset refuses nothing; `Devices = none` refuses any GPU; a `[*]` `device-draft` counts; the
   `set_model_profile` path judges the new text (an e2e through it, not only `write_file`).
4. **2g web UI** (designer's brief first): the per-GPU sliders, `n-gpu-layers` and `n-cpu-moe` sliders,
   the Draft device and Vision GPU lists. Done when: the designer's review; the fe's block arithmetic
   passes the copied `gpu_split.rs` vectors.
5. **J1 `override-tensor`** (`pai-core`, `pai-manager`, `pai-bff`): `tensors` in the reply, the key move,
   the two rules with the exemption. Done when: a 3-shard fixture lists every tensor in file order; a
   header of 20 001 tensors gives 20 000 and `tensorsTruncated`; a header of 20 000 tensors with
   long names gives the rows within 917 504 bytes and `tensorsTruncated`, and its pipe reply round-trips
   under `MAX_FRAME`; `a=CPU, b=ROCm0` is 422
   `override-tensor-space` `[2]`; `x=cpu` is `override-bad-device` `[1, cpu]`; the same values already on
   disk in the section do not block a save of another key; `x(=CPU` is not refused; `devices_outside`
   reads `-ot` devices: on `Devices = ROCm0`, `blk\.0\.=ROCm1` is `model-profile-device-outside`
   `[p, inst, override-tensor, ROCm1]` at the four points of L4, `blk\.0\.=CPU` saves.
6. **2j web UI** (designer's brief first). Done when: the designer's review.

Security: no new boundary. The read is the memory check's own (root opening a path a `pai` member
wrote, regular files only, header bounded), now answered to a `pai` member through the `As` gate; the
reply carries counts, names and sizes of a GGUF, never other bytes. The device bound makes the server
profile's `Devices` a hard limit on every GPU a model profile names, so a `pai` member cannot grow an
instance's GPU set from a model profile; it fails closed (refused before writing). The new keys are written under
`configure` and judged by the manager as every model profile key; their failures fall on the
instance's model load (facts 1, 3, 4), never on the manager.

#### (5) Decisions (user, 2026-11-21): 1, 2 and 4 the recommendation, 3 the second option

The questions as they were asked:

1. **Which `model` the sliders read**: the saved one (the page re-reads after a save that changes
   `model`); or the unsaved form value, a path the manager reads only under the models folder.
2. **An `hf-repo` profile not yet downloaded**: no layer facts (raw weights, as the GUI with no model);
   or, after M1/M2, the facts from the repo's remote header read by the bff.
3. **A draft device, vision GPU or `override-tensor` target outside the server profile's `Devices`**:
   flagged on the page, saved; or refused by the manager at the pair (as R3's memory check), which
   also makes the server profile a hard bound on every device a model profile names.
4. **`moe-cache-mib` on the web**: later, with its floor moved to `pai-core` after J1; or in 2g with the
   range rule only (the GUI's floor not applied on the web).

### Choosing the model file on the web (step 10, "Choosing the model file"): accepted (user, 2026-11-21)

The requirement (user, 2026-11-21): on the web model profile page, `hf-repo` offers the GGUF files
(quants) of the Hugging Face repo instead of free text, and `model` offers the GGUF files already in
the models folder. A second source, the director's model store (Part 2, "The model store"), must
fit beside Hugging Face later without a redesign.

**What exists.** `pai-app` `hf.rs` (module header) does the HF side for the GUI and `pai`: `parse_spec`
and `valid_repo_id` (the repo id rule, also applied to every id the remote answers), `list_repo` (two
GETs, `api/models/<repo>/refs` then `tree/<commit>?recursive=true`, grouped into `Candidate`s by a mirror
of llama.cpp's file rules, each with its shards, size, sidecars and the tree's `lfs.oid`), all through
the system `curl` with the URL and headers on stdin (`-K -`), `-L`, `--connect-timeout 20`,
`--max-time 120`, a token from `HF_TOKEN` or the HF CLI file, and the endpoint from `MODEL_ENDPOINT` /
`HF_ENDPOINT`. `pai-bff` cannot link `pai-app` (playbook). The models folder an instance uses is its
server profile's `ModelsDir`, else `paths::instance_models_dir()` (`launch::with_instance_defaults`);
the bff's account cannot read it on Linux (`/var/lib/private-ai` is 0750 `private-ai`, and a
`ModelsDir` may be anywhere), the manager (root, LocalSystem) can. The manager's model file check
already resolves a `model` value against the instance's working directory (`service.rs`
`missing_model_files`) and skips a profile carrying `hf-repo` (`FETCH_KEYS`: llama-server fetches it).

**(1) Who calls Hugging Face.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. The bff** (unprivileged `private-ai-bff`, sandboxed unit, already `AF_INET`; Windows `NT SERVICE\private-ai-bff`) | Move the listing half of `hf.rs` to `pai-core` | A hostile or spoofed answer is parsed by the least privileged process; the caller is already a signed-in `pai` member | **Recommended** |
| B. The manager (root, LocalSystem) | Same move, a new method | Remote JSON parsed as root; the manager gains outbound network for a read the bff can do | Rejected |
| C. A helper run as the engine's account | A transient unit or a child per call, a new seam | No gain over A: the listing writes nothing | Rejected |
| D. The browser, straight to huggingface.co | No backend code | The bff's CSP and the token would have to reach the browser; the node's outbound policy no longer applies | Rejected |

A also suits step 14: a repo's file list is the same from any machine, so the hub's bff lists it and
only the download needs the node.

**(2) The outbound boundary (SSRF).** The browser sends a repo id only, never a URL or a host. The bff
holds it to `valid_repo_id` before any network (refused `hf-repo-invalid`, nothing fetched), and builds
the two URLs from a **fixed** endpoint `https://huggingface.co/`: the bff ignores `MODEL_ENDPOINT` and
`HF_ENDPOINT` (a mirror can come later as a `bff.ini` key). curl gets, on top of today's config:
`--proto =https`, **no `-L`** (a redirect answers `hf-repo-moved`, so no request reaches a host the
answer names; curl cannot restrict a redirect's host, only its protocol: `--proto-redir`, man curl),
`--connect-timeout 10`, `--max-time 20` (under a route deadline of 25 s), and `--max-filesize 16M` (curl
8.4.0 and later also abort an answer of unknown length at the limit; older copies only refuse a
declared length: man curl, `--max-filesize`). At most two HF calls run at once in the bff (`hf-busy`,
429, beyond). Every id and path in the answer stays held to `valid_repo_id` and `safe_repo_path`, as
today. Only a session reaches the route, so an anonymous visitor cannot make the node call out.

**(3) The token: public repos first.** The first slices send none: a gated, private or missing repo
answers HF's 401, 403 or 404, all one refusal `hf-repo-unavailable` (args: the repo). The token waits
for item 13's machine-wide state, because llama-server needs the same token when it fetches an
`hf-repo` at load (the design is (9), which replaces the rest of this sentence): the proposal then is one secret the manager owns (beside `bff.ini`'s secret, root
and `private-ai-bff` read, written only through the manager by `configure`), handed to the instances
as `HF_TOKEN` in their environment and to the bff's curl on stdin, never in an argv or a reply.

**(4) Which models folder, and who reads it.** (Superseded in part on 2026-11-21: the walk lists the one
folder of "One models folder for every engine", below; the bounds stay.) Per **node**, not per instance: a model profile belongs
to the node's pool and may be assigned to several instances. The listing is the union of the distinct
effective `ModelsDir`s of the engine's server profiles (each `ModelsDir`, else
`paths::instance_models_dir()`), each folder with the server profiles that use it. The manager walks
them (new `ModelFiles` / `ModelFilesAs`; as built in M3, 2026-11-23: `control` asked quietly, as `Devices`, since the one folder is world-readable (0755 today, 2775 after F3) and a password prompt for a listing gains nothing; the `As` form for a current `pai` member as for every `As` method):
regular files ending `.gguf` (any case), recursive to depth 6, symlinked directories not followed,
dot-folders skipped (`.hf-staging`, the store's staging), at most 5000 rows listed and 50 000 entries visited (every entry, before filtering) per walk, either
bound ending it with `truncated: true` (as built in M3, 2026-11-23), a split model shown once as its first shard (`-00001-of-0000N.gguf`, what llama.cpp
loads), a folder that cannot be read answered as that folder's `error` and not as the route's failure.
The value offered is the **absolute** path, so it names the same file on every instance whatever its
working directory. Risk accepted: a `pai` member can point a `ModelsDir` anywhere and so list `.gguf`
names there through root; a `pai` member is an administrator.

**(5) The routes** (behind a session; errors as `{key, args}`).

- `GET /api/hf/files?repo=<org>/<repo>` answers
  `{"source":"hf","repo":"o/r","revision":"<commit>","files":[{"tag":"Q4_K_M","file":"<path in repo>","shards":1,"size":<bytes>,"sha256":"<lfs oid>","sidecars":{"mmproj":"<path>"|null},"value":{"hf-repo":"o/r:Q4_K_M"},"default":true}]}`.
  `value` is what a pick writes into the profile: `hf-repo = <repo>:<tag>`, plus `hf-file` only when the
  tag alone does not name one file (llama.cpp's `--hf-file`). The store will answer the same shape with
  `"source":"store"` at its own route (Part 2), so the picker reads either.
- `GET /api/node/model-files` answers
  `{"source":"local","dirs":[{"dir":"/abs","serverProfiles":["default"],"files":[{"path":"/abs/models/o/r/x.gguf","size":<bytes>,"shards":1,"category":"models"|"mmprojs"|"mtps"|"dflashs"|null}],"truncated":false,"error":null}]}`;
  `category` is the first subfolder under the folder (the GUI's `model_scan::Category::subdir` layout),
  so the `model` picker offers `models` and uncategorized files and the same reply can later feed the
  `mmproj` and drafter pickers.
- Keys: `hf-repo-invalid` 400, `hf-repo-unavailable` 404, `hf-repo-moved` 502 (args: the repo),
  `hf-unreachable` 504 (connect, timeout), `hf-bad-answer` 502 (not JSON, too large, no branch),
  `hf-tool-missing` 503 (no curl), `hf-busy` 429; the model files route relays the manager's refusals as
  every `As` route does (`session-*`, `client-*`), and the folder errors `models-dir-unreadable` (args:
  the folder) inside the reply.

**(6) Caching.** HF listings: in the bff's memory, keyed by repo, 10 minutes, at most 64 repos, gone at
restart (a listing is pinned to a commit, so a stale one still names files that exist). Local folders:
no cache; the walk is cheap and the page asks when the picker opens.

**(7) Slices** (each test first; Linux, the Windows code type-checked).

- **M1. The listing in `pai-core`.** `parse_spec`, `valid_repo_id`, `safe_repo_path`, the `Fetch` seam,
  `Curl` and `list_repo`/`build_listing` move to `pai-core` `hf`; `pai-app` keeps search, download and
  fit and calls the moved code. A curl profile for the bff: fixed endpoint, `--proto =https`, no `-L`,
  the bounds of (2). Done when: `pai-app`'s hf tests pass unchanged; new `pai-core` tests pin the bff
  profile's config lines (no `location`, `proto`, `max-filesize`, timeouts) and that the endpoint
  ignores `HF_ENDPOINT`.
- **M2. `GET /api/hf/files`.** Done when, against a fake `Fetch`: an invalid repo is 400 and fetches
  nothing; no session is 401 and fetches nothing; 401, 403 and 404 map to `hf-repo-unavailable`; a 3xx
  to `hf-repo-moved`; a second call within 10 minutes fetches nothing; a third concurrent call is 429;
  `value` carries `hf-file` only for an ambiguous tag.
- **M3. `ModelFilesAs` and `GET /api/node/model-files`** (amended 2026-11-21 by "One models folder for
  every engine" (3): one folder). The manager lists the node's one models folder:
  `paths::instance_models_dir()` until F1 introduces `paths::models_dir()` and points the listing at the
  new folder (a one-line change in F1). Reply `{"source":"local","dir":"<abs>","files":[...],
  "truncated":bool,"error":null|{key,args}}`. Done when, on a redirected temp root: files listed by
  absolute path, shards collapsed, the depth and entry bounds hold (`truncated` true past them), a
  symlinked folder is not followed, a dot-folder is skipped, a missing or unreadable folder is a 200
  with `files` empty and its keyed `error`, a non-`pai` principal is refused, and the bff relays the
  reply.
- **M3b. The save takes the model source, from the lists only** (added 2026-11-23, brief 22E; the user chose the check of `hf-file` against the repo's listing at save, accepting that a save fails while Hugging Face is unreachable and the cache is cold; after M2
  and M3, before M4). Today the web save refuses `model`, `hf-repo` and `hf-file` (they are in
  `checks::MODEL_PROFILE_KEYS_NOT_ON_WEB`). They move to `WEB_MODEL_PROFILE_KEYS`, with one rule on the
  section as the save leaves it: exactly one source, `model`, or `hf-repo` with an optional `hf-file`
  (the page sends the chosen source and `null` for the other keys); otherwise 422
  `model-profile-bad-source` (MP1's key) `field` `model`. **Who enforces "listed only"**: the bff, at
  the save, and only for a value that differs from the one on disk (a `model` the GUI or `pai` wrote
  elsewhere stays saveable while the page leaves it alone). `model`: a member of M3's listing, asked
  through `ModelFilesAs` in the same save (the manager's folder: `paths::instance_models_dir()` until F1,
  then `paths::models_dir()`, nothing in this slice changes); not listed is 422
  `model-profile-model-not-listed` `[path]` `field` `model`. `hf-repo`: `valid_repo_id` (422
  `hf-repo-invalid` `field` `hf-repo`); `hf-file`: a file of M2's listing of that repo, read through
  M2's cache (warm: the picker just listed it), not listed 422 `model-profile-file-not-listed` `[repo,
  file]` `field` `hf-file`; HF failing at that moment answers M2's keys (`hf-repo-unavailable`,
  `hf-repo-moved`, a 503 for no answer) with nothing written. The manager adds nothing: a `pai` member
  may already name any path through the GUI or `pai` (the same trust), and the manager has no network
  for the HF half; its existing checks still run (text, comment markers, the model-file check for a
  profile in effect). Done when: a save of a listed `model` writes it and drops `hf-repo`/`hf-file`;
  of a listed repo and file writes both and drops `model`; an unlisted path, an unlisted file, an
  invalid repo, both sources, and `hf-file` without `hf-repo` are each refused with the key and field
  above and no write asked; an unchanged out-of-folder `model` saves with another key changed; HF
  down at a changed `hf-file` refuses with nothing written; the key lists' pin test moves the three
  keys; each against the fake manager and a fake `Fetch`.
- **M4. The pickers.** The designer's brief, then the fe: `hf-repo` and `model` as pickers fed by M2 and
  M3 (whether free text stays is the brief's). Done when: the designer's review.
- **Later**: the token (item 13's state), the store source (Part 2), `mmproj` and drafter pickers from
  M3's `category`.

**(8) Decisions (user, 2026-11-21): the recommended answer to each.** 1. Public repos only now; the
token with item 13's machine-wide state. 2. Every models folder of the node's server profiles, grouped
by folder (superseded on 2026-11-21 by "One models folder for every engine": M3 lists that one folder). 3. Hugging Face only, a fixed endpoint, no mirror. The questions as they were asked:

1. **The token**: public repos only now, the token with item 13's machine-wide state (one secret the
   manager owns, given to the instances and the bff); or the token in this step already.
2. **Which folders**: every models folder of the node's server profiles, grouped by folder; or only the
   folder of the `default` instance's server profile.
3. **A mirror**: Hugging Face only (fixed endpoint); or an endpoint the administrator sets in `bff.ini`.

**(9) M5: the Hugging Face token by authentication: accepted (user, 2026-12-03); built.** The
user's words (translated, 2026-11-21): "Of course the token towards Hugging Face will then be handled
through authentication." Their answers (2026-12-03): the device code flow; the scope `gated-repos` only;
one public OAuth app of the project, its client id the default and `bff.ini` overriding it; one account
per node. `pai`'s own downloads keep the user's own `HF_TOKEN` and never read the node's. This text
replaces the proposal of 2026-11-21, including its `LoadCredential=` and its bff-readable `hf.ini`.

**Status (2026-12-03).** M5a to M5h are on `main` and installed on this node (framework 2.99.2, llama.cpp
1.1.0+pai4); reviewed against this text that day. M5f was also checked on the package's binary against a
local stub (the `hf_oauth_` string reached `/refs`; the coordinator's report). No account has been
connected: `DEFAULT_CLIENT_ID` is `None`. Left: M5i, the user's. `protected_file.rs` is type-checked and
has written no `hf.ini` on a Windows machine. "The flow" and its rulings are as built.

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

**llama.cpp's gap (v1.1.0, and master on that day).** `common/hf-cache.cpp` `is_valid_hf_token` takes
`hf_` plus alphanumerics, 37 to 256 bytes. An `hf_oauth_` JWT fails it (underscore, dots, likely the
length), so `api_get` lists **without** the token ("invalid token, authentication disabled") and a gated
repo's listing is 401. The file transfer (`download.cpp` 349) sends the token unchecked. So `HF_TOKEN`
alone does not make a gated `hf-repo` download work: the engine needs a patch (M5f). The router copies
its environment at its start (`server-models.cpp` 419) and its models inherit it.

**Where the secret lives.** Two files in the framework's config folder, both written by the manager only,
temp file created with its final rights, fsync, rename, under `writing`.

| File | Holds | Linux | Windows |
| --- | --- | --- | --- |
| `hf.ini` | `[Hf]` `AccessToken`, `RefreshToken`, `IssuedAt`, `ExpiresAt` (Unix seconds), `Scopes`, `Account`, `ClientId` (the one that obtained it: a refresh must use it) | `/etc/private-ai/hf.ini`, 0600 root:root | `config\hf.ini`, protected DACL at creation `D:P(A;;FA;;;SY)(A;;FA;;;BA)`: `config\`'s inherited ALL SERVICES read must not reach it |
| `hf-token` | `[Hf]` `AccessToken`, `ExpiresAt` | `/etc/private-ai/hf-token`, 0640 root:`private-ai` (the pattern of `INSTANCE_GROUP`) | `config\hf-token`, inherits `config\`'s DACL: ALL SERVICES read, so any service on the machine running as a virtual account can read it (a limit, stated) |

Both are kept apart from `bff.ini` and `manager.ini` (0644). `hf-token` is replaced first, then `hf.ini`;
a clear removes `hf-token`, `hf-token.tmp`, `hf.ini.tmp`, `hf.ini` in that order (M5j; a crash mid-write
leaves a temp file with its final rights; `hf.ini` last, so an interrupted clear still shows a record).
A leftover temp file's tokens are not revoked at Hugging Face (accepted). A crash between the two leaves an access token the instances may use
and an older pair; the next refresh rewrites both.

Alternatives not taken: `LoadCredential=` with an absolute path (the unit is in the **engine's** package,
so every change restarts the instances; a missing absolute path fails the start unless `SetCredential=`
gives a default; the same user reads it in the end; Windows has none). `LoadCredential=` of the whole
`hf.ini` would also hand llama-server the refresh token. The manager refreshing: it would put an
internet client in the root process.

**Verbs** (D-Bus and pipe, bff account only; every one else `NotAuthorized`; the log names the verb and
`hf.ini`, never a value; in `pai-core` the tokens are `pai_core::hf::Token`, whose `Debug` is `***`; the wire requests hold the record's
text and derive no `Debug`).
- `SetHfTokenAs(principal, record)`: `configure`, a current `pai` member. Replaces whatever is there.
- `ClearHfTokenAs(principal)`: same; removing what is absent is ok.
- `HfCredentials() -> record or none`: `is_bff` with no principal, the one call that answers a secret. No
  plain form for a `pai` member.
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
fixed endpoint, 10 s / 20 s, 16 MiB). New `bff_curl_post_config(url, body, content type)`: the body is a
`data-raw` line **on stdin**, values percent-encoded by us and passed through `curl_value`; only
`oauth/device`, `oauth/token`, `api/whoami-v2` (GET) and `api/credentials/revoke` are asked. `verification_uri`
must begin `https://huggingface.co/`, else 502 `hf-bad-answer`. Answer bodies are parsed, never logged.

**Routes** (behind a session; the mutating ones under the existing `Origin`/`Host` guard).
- `GET /api/hf/account` -> `{configured, connected, account, scopes, expiresAt, state, flow}`; `configured` is
  a client id set, whether or not a record is held (M5j); `state`
  `none|ok|refresh-failed|expired`; `flow` `null`, `{"state":"other"}` for another session's, or the
  owner's `{state: pending|denied|expired|failed, key, userCode, verificationUri, expiresIn}`. Never a
  token or a device code. The page polls this read; it moves no idle deadline.
- `POST /api/hf/account` (empty body) -> 202 and the owner's `flow`; a second press in the same session
  answers the same flow with no request; another session's pending flow is 409 `hf-flow-running`.
- `DELETE /api/hf/account/flow`: the owner cancels; 204; another's is 409 `hf-flow-running`.
- `DELETE /api/hf/account` ("Disconnect" below): reads the record, `ClearHfTokenAs`, then revokes the **refresh** token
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
  locks. A sign-out after the claim does not stop the write.
- **The flow ends before any revoke**, so the page does not wait on HF. A pair that was not written is
  always revoked: claim lost, set failed, user refused, scope too wide, bad answer (below).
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
  clear, M5d around `SetHfTokenAs`. So a refresh lands before DELETE's read (DELETE revokes the new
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
- **No `refresh_token` in a refresh answer** keeps the old one (RFC 6749 6; huggingface_hub): `pai-core`
  gets a refresh parser taking the old token; the device flow's keeps requiring one.
- **`ScopeTooWide` on a refresh**: the new refresh token is revoked when it came and differs from the
  held one, else the new access token alone; the held tokens are never revoked. Nothing is written and
  the held refresh token is marked refused (`refresh-failed`). `AnswerError::ScopeTooWide` therefore
  carries the tokens (M5d revokes them too); their `Debug` is `***`.
- A 200 that does not parse gives nothing to revoke: the next tick asks again.

**Disconnect.** One blocking task does it all under `WriteState`: take `record_lock`, read the record,
`may_write`, clear the record, `landed`, empty the listing cache (also emptied before), end the flow
("The flow"), take the pending pair if there is one, release the lock, revoke its refresh token and the read record's. It ends whatever
the handler does. The handler waits `WRITE_TIMEOUT` (15 s): not asked is 503 and the task never clears;
asked is 504 and the task goes on; landed waits `HF_TIMEOUT` (25 s) more for `revoked`, then answers 200
`{"revoked": false}`. `revoked` is the read record's revoke.
- The read first: `Io` (an unreadable or malformed `hf.ini`) still clears, with `revoked: false`.
  `NotAuthorized` is the bff's own account refused: 502 `client-not-authorized`, the session stays;
  `Unavailable` is 503; any other is 502 `client-other`. None of those three clears.
- The clear's error is re-read only for `Io`, `Unavailable` and a lost answer (`Other`): no record means
  it landed. Any other error, a record still there, or a failed re-read answers the clear's error and
  revokes nothing. `NotAuthorized` from the clear is the user's: 403, the session ends.
- A listing is kept only if its generation is checked under the cache's lock, which `clear` holds when it
  moves it on.

**The listing** (M2, and the saves that read it) sends the access token only while `now < ExpiresAt`.
A 401 or 403 with the token is asked **once more without it**, because a bad token breaks public repos
too; the second answer stands. The token's read is bounded at 2 s (`HF_TOKEN_TIMEOUT`, apart from
`MANAGER_TIMEOUT`): a manager that does not answer by then gives no token and the listing goes on
anonymously, `HF_TIMEOUT` still bounding the whole. The tree cache is emptied on connect and on disconnect, and by a disconnect made while a read
runs (a generation number), so no gated listing outlives the account. One account per node: every
signed-in administrator sees the gated listings it opens (the user's choice).

**The instances.** `run-instance` (never `save-slots`, `wait-ready` or the probes) reads `hf-token` and
sets `HF_TOKEN` on llama-server's command when the file is readable, `ExpiresAt` is in the future, and
the environment has no `HF_TOKEN`, `MODEL_ENDPOINT` or `HF_ENDPOINT` (an administrator's own token wins;
a mirror must never be sent it). Any other case starts the server with no token and one journal line
keyed, no value, except (M5j) when `hf-token` is confirmed absent (not found; an unreadable one is not)
and none of the three variables is set: silent. It is environment only: not in the argv, `launch@<id>.ini`, the `applied` record, the
shown command line, so nothing becomes `pendingRestart`. Known limit: a running router keeps its
token; after its expiry **new** downloads, public ones included, are 401 until a restart (cached models
still load: `get_repo_commit` catches and the cache answers); the same after a disconnect, whose revoke
kills that token, and after a refresh if HF ends the replaced access token (unknown: M5i). The manager restarts nothing for it.
If the measured lifetime is under 24 h, stop before M5g: the patch must then read the file per request.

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
Plain HTTP on a LAN `Listen` exposes the session cookie as today; the user code seen there is useless
without the session, a captured session can disconnect or connect another account.

**Packaging.** No conffile, no `bff.ini` change on upgrade, no unit change for the bff (it already goes
out on 443 and asks the manager on the bus; `hf.ini` needs no file access) or for the instances. Upgrades
keep both files. Deb: the core's `postrm purge` removes the two files and their `.tmp` (M5j) (today purge keeps the whole
configuration: the exception is the secret). Rpm: `%postun` on the last erase (`$1` 0) removes the same four, rpm
having no purge. Windows: an uninstall **keeps** them (a MajorUpgrade uninstalls first, so a
`RemoveFile` would sign the node out at each upgrade); the docs say to disconnect first. A downgrade to a
release without M5 leaves both files unread. macOS: no manager and no bff, so none of this; `pai` reads
the user's `HF_TOKEN`.

**Slices**, in order; each deployable alone, before the client id exists included.
- **M5a** (`pai-core`: new `hf_account.rs`, `hf.rs`, `bff_cfg.rs`; pure). The record's parse, render and
  rules; `ClientId` from a `bff.ini` text; `bff_curl_post_config`; the parsers of the device, token,
  refresh, whoami answers; `poll_step` (interval, errors) and `refresh_due`. Red first: each row of the
  facts' error codes; a token with a newline or a quote refused; a wider scope refused; the config's
  `data-raw` never in an argv; `Debug` of every type shows `***`. Done when: those pass.
- **M5b** (`pai-manager` `service.rs`, `dbus.rs`, `pipe.rs`; `pai-core` `client.rs`, `client/*.rs`,
  `checks.rs` key, `cli.toml`). The four verbs, the two files. Red first: modes 0600 and 0640 with the
  group, no wider temp file; a non-bff caller, a non-member principal and a malformed record each refused
  with nothing on disk; `RefreshHfToken` with a stale hash is `Changed`, with no record creates none;
  clear is idempotent; no value in the action log; both transports. Windows: the SDDL pinned as text,
  type-checked. Done when: those pass.
- **M5c** (`pai-bff` `hf.rs`, new `hf_account.rs`, `lib.rs`, `main.rs`). `GET` and `DELETE
  /api/hf/account`, the refresh task, the token in the listing. Red first, against a fake HF and a fake
  manager with a fake clock: a listing carries the token on stdin and not in the argv; 401 with it is
  asked once without; expired is not sent; a refresh happens once under two ticks; a disconnect during a
  refresh writes nothing and revokes; `invalid_grant` is asked once; the cache is emptied; no reply or
  captured stderr holds a token; no session is 401. Done when: those pass; on this node the account reads
  `configured: false`, and public listings work as before.
  An `Io` answer of `SetHfTokenAs` or `RefreshHfToken` does not mean that nothing was written (M5b's
  review): the bff re-reads `HfCredentials` before it revokes a pair, in M5c and in M5d.
  Also red first (the rulings under "Refresh" and "Disconnect"): each row of the pending table, a retry
  after a lost answer that had landed (`Changed`, the whole pair held) revoking nothing; a refresh
  answer with no refresh token; `ScopeTooWide` revoking no held token; a refresh landing between a
  DELETE's start and its clear leaves no unrevoked pair, in either order; a handler that timed out still
  revokes; DELETE with a pending pair; an unreadable record cleared; the bff's own `NotAuthorized` keeps
  the session; a hung manager does not stop a public listing. `pai-core` `hf_account.rs` changes too.
- **M5d** (`pai-bff` `hf_account.rs`, `session.rs` peek). The device flow. Red first: an unset client id
  is 409 and sends nothing; two presses send one request; another session gets 409 and no code; a
  `slow_down` waits longer; a sign-out, a cancel, the deadline each end it with no write, an answer that
  lands after them included; a too wide scope revokes; a refused principal revokes; a foreign
  `verification_uri` is 502; each ruling after "The flow". `SetHfTokenAs` runs under `record_lock`; on an error that the re-read shows
  did not land: an older record held is written back with `RefreshHfToken` (its own digest; this
  repairs `hf-token`), none held is cleared with `ClearHfTokenAs`, then the new tokens are revoked; a
  failed re-read or repair revokes all the same, flow `failed`. Done when: those pass.
  `pai-core` `hf_account.rs` (`AnswerError::Bad`) changes too.
- **M5e** (`fe`, the contract). The designer's brief, then the page: connect, the code and link with
  Copy, waiting, connected with the account (or none), refresh failed or expired with Connect again,
  disconnect, not configured. Done when: the designer's review; the UX states are in `STATES`.
- **M5f** (`patches/llama.cpp/0007-hf-oauth-token.patch`, its README entry, `LLAMA_CPP_REVISION` 4).
  `is_valid_hf_token` also takes `hf_oauth_` plus `[A-Za-z0-9._-]`, at most 8192 bytes; the old rule
  unchanged; still no control character. Done when: the patch applies to the built tag and an
  `hf_oauth_` string reaches `/refs` (a local stub endpoint with `MODEL_ENDPOINT`). The engine's package
  restarts the instances: the user's go-ahead, not the standing one. Upstreaming is the user's call.
- **M5g** (`pai-core` `hf_account.rs`, `launch.rs`; `pai-manager` `manager.rs`). `HF_TOKEN` in
  `run-instance`. Red first: set when valid; absent when expired, unreadable, malformed, or with any of
  the three variables present; argv, `applied`, the shown command line unchanged. Safe alone; useful for gated repos only with M5f's engine installed.
- **M5h** (`xtask` `system_files.rs`, package tests; docs agent). The purge and erase lines; the guides,
  the drawn views, `AGENTS.md`. Red first: the script text removes exactly the two files (the four with M5j), on purge and
  not on remove or upgrade.
- **M5j** (after the review of 2026-12-03): the silent start, the two `.tmp`, `configured`, as written above.
- **M5i, the real check** (the user): connect on this node, note `expires_in`, `scope`, whether
  `whoami-v2` names the account, one gated listing and (M5f, M5g) one gated download; whether an access
  token is still accepted after its refresh (`whoami-v2`, the next day); disconnect.

**The user's**: 1. register the app (huggingface.co/settings/applications/new: no secret, scope
`gated-repos`; a redirect URI if the form insists, `http://localhost`, never used by the device flow) and give the
client id, or put it in `bff.ini`; blocks M5i only. 2. The go-ahead for llama.cpp 1.1.0+pai4 (M5f), its
instance restarts. 3. Accept the terms of one gated GGUF repo with that account, for M5i.

**(10) Searching Hugging Face and the optional file fields (brief 38, user 2026-12-04): proposed
(architect, 2026-12-04).** The requirement: a Hugging Face search from the web (38H) and the
projector and the draft model as editable file fields (38K), on top of (1) to (7) above, which stay.
Engine facts read in the engine's clone at **v1.1.0** (`common/arg.cpp`, `common/preset.cpp`,
`tools/server/server-models.cpp`; the line numbers are that tag's):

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
`pai` member as every route; bff to huggingface.co: the bff's runner, fixed endpoint, `-q`, no `-L`,
`proto =https`, 10 s connect, 20 s total, 16 MiB, under `HF_TIMEOUT`, unchanged. What crosses:
- **Out**: `q` held to `parse_query` (trimmed, spaces folded, 1 to 200 characters, no control
  character), then percent-encoded byte by byte (RFC 3986 unreserved kept), so no quote, space or
  newline reaches the curl config or the URL; `sort` is one of three words mapped to fixed literals
  (`downloads`, `likes`, `lastModified`), never the browser's text. Else 400 `hf-search-invalid`,
  nothing fetched. The fields are one `expand%5B%5D=<field>` each (`downloads`, `likes`,
  `lastModified`, `gated`, `siblings`, `gguf`), as `pai`'s `search_url` sends them, not a comma list;
  no `private` (no token, so no private row).
- **Back**: remote JSON parsed by the least privileged process (A of (1)); every `id` held to
  `valid_repo_id`, a failing row dropped; numbers read as `u64` or absent; `updated` answered only when
  it parses as an RFC 3339 time, else `null`; quant tags derived by `quants_of` from `rfilename`s. The
  search answer is **display only**: no field of it is written into a profile. A pick goes through
  `GET /api/hf/files` of the chosen repo, and the save checks against that listing (M3b), so a forged
  search row can at worst show a wrong label.
- **A spec is not a query** (`pai`'s `classify_input`): a `q` that `parse_spec` accepts answers 200
  with `"spec": "<org>/<repo>"`, `repos` empty and nothing fetched, so the page opens the quants step
  without a TypeScript copy of the repo rule; every other answer has `"spec": null`.
- **No token** (the brief's H.6, accepted): the search finds the same public rows either way. Cost
  accepted: searches spend the node's per-IP budget, not the account's.
- **Bounds**: a cache of the answered rows (not the raw body) per `(q, sort)`, 10 minutes, 32 entries,
  gone at restart; its own pool of **2** searches at once (a second semaphore beside the listings' 2,
  so a search never blocks the quant read after it; at most 4 curl children), the third 429 `hf-busy`;
  and a **node-wide window of 100 searches per 300 s** that reach Hugging Face (cache hits not
  counted), the 101st 429 `hf-rate-limited` with nothing fetched. Why the window: the 500 per 300 s are
  shared per IP by every listing (2 calls each), the account's checks and whatever else leaves that
  address; 2 searches at once at under 0.5 s each could spend them in about two minutes from one
  script with a session; 100 leaves room for 200 listings. A fixed window with the router's `Clock`,
  one test on the fake clock. HF's own 429 is 429 `hf-rate-limited`; no answer 504 `hf-unreachable`;
  not JSON, not an array, over the cap 502 `hf-bad-answer`; no curl 503 `hf-tool-missing`.
- **Attackers.** A visitor without a session: 401, nothing fetched. A `pai` member (or a stolen
  session): makes the node send at most 100 searches per 5 minutes to one fixed host; cannot choose
  the host, the scheme, a redirect or a header. A hostile or spoofed Hugging Face: 16 MiB of JSON into
  the unprivileged bff, ids held, labels only. Fails closed: any parse doubt drops the row or answers
  `hf-bad-answer`.

**(b) The `gguf` field: requested (recommended, a preference).** Without it a row loses `params` and
`kind` (the MoE or dense marker, the one fact that tells a 30B-A3B from a dense 32B in the list).
Cost: about 5 times the bytes between Hugging Face and the bff (319 KB against 58 KB for 30 rows,
measured in the brief), still under a second and far under 16 MiB; the browser gets the slim rows
either way; the rate budget counts calls, not bytes; the cache absorbs repeats. Dropping it is a
one-line change later if the weight ever matters.

**(c) Moving the search to `pai_core::hf`.** `search_url`, `percent_encode`, `hits_from_search`,
`SearchHit`, `quants_of`, `model_kind` and `parse_query` move from `pai-app` `hf.rs` to `pai-core`
`hf` (the bff links `pai-core` only); `search_url` takes the sort; `SearchHit` gains `likes` and
`updated`. `pai-app` keeps `search` (its `Curl` with `-L`, the endpoint variables and the user's token),
`classify_input`, `kind_label`, `format_count` and the download, calling the moved code; `pai`'s search
keeps `sort=downloads`. Its tests move with the functions.

**(d) The save of `mmproj`, `model-draft` and `hf-repo-draft` (38K): the bff enforces, as M3b.**
- `mmproj` and `model-draft` leave `MODEL_PROFILE_KEYS_NOT_ON_WEB` for `WEB_MODEL_PROFILE_KEYS`.
- A changed `mmproj` or `model-draft` must be a path of the manager's walk (`ModelFilesAs`, asked
  **once** per save however many of `model`, `mmproj`, `model-draft` changed), else 422
  `model-profile-model-not-listed` `[path]` with `field` the key: the key exists, crosses the manager
  untouched, and its page text ("{0} is no longer in the models folder") fits every file field. A
  value the body leaves alone is not checked (a hand-written path stays saveable).
- `hf-repo-draft`: `parse_spec` before any network (422 `hf-repo-invalid` `field` `hf-repo-draft`);
  then the value must equal the `value["hf-repo"]` of one candidate of that repo's cached listing whose
  value has **no** `hf-file`, else 422 `model-profile-file-not-listed` `[repo, tag]` `field`
  `hf-repo-draft`; Hugging Face failing then answers M2's keys at 503, nothing written.
- **The draft has at most one source**: `model-draft` and `hf-repo-draft` together are refused, 422
  `model-profile-bad-source` `field` `model-draft`, judged only when the body touched either key (a
  hand-written pair does not block every other save). Why it matters beyond tidiness: llama.cpp reads
  that pair as a repo plus a file inside it (`arg.cpp` 4341), so the web must never write it by
  accident. The ambiguous draft quant could be expressed that way; not now (one key with two meanings,
  and the walk check would refuse the file): the brief's disabled quant stays.
- **The manager**: `hf-repo-draft` joins `MODEL_PROFILE_TEXT_KEYS` (the `;`/`#` rule) and
  `MODEL_PROFILE_STAY_KEYS` (every model key is a stay or a placement key). Nothing else: the manager's
  model-file check (`service.rs` `missing_model_files`) and memory estimate read `model` only, so no
  draft skip is needed (verified 2026-12-04, no reader of `model-draft` in `crates/manager/src`).
- **The writer**: `hf-repo-draft` is a new key, so `pai-app`'s `ModelProfile` gains `hf_repo_draft`,
  read in `from_keys` and emitted by `render_section` beside `model-draft`, or a `pai` save drops it;
  the pin test `web_key_lists_are_exactly_what_render_section_writes` then names it.
- **Left as is, said**: `bench/spec.rs` 831 turns a draft off by unsetting `model-draft` only, so a
  profile with `hf-repo-draft` keeps its draft in a benchmark sweep; a hand-written `spec-draft-hf` or
  `hfd` spelling bypasses these checks, as every alias already does (`preset.cpp` 251-261). A draft
  repo with no `spec-type` may be served as MTP or DFlash by llama.cpp's inference (`arg.cpp`
  393-402); `spec-type` is not on the web yet.

**Slices.** 38H1: the move (c), done when `pai-app`'s hf tests pass and the moved ones pass in
`pai-core`. 38H2: the route (a), done when, against a fake `Fetch` and the fake clock: invalid `q` or
`sort` 400 with nothing fetched; no session 401 with nothing fetched; a spec answers `spec` with
nothing fetched; the URL carries the six fields and `limit=31`; 31 rows give 30 and `more`; a bad id is
dropped; a repeat within 10 minutes fetches nothing; a third concurrent search is 429 `hf-busy` while
two listings still run; the 101st fetch in a window is 429 `hf-rate-limited`; HF 429, no answer, junk
and no curl map to their keys. 38K: (d), done when each refusal above holds with no write asked, a
listed `mmproj` and a listed draft quant save, setting one draft source with the other sent `null`
drops it, and the pin test names `hf-repo-draft`.

**(11) The projector and the draft from the main model's repo (defect 19c, brief 40; user
2026-12-04): proposed (architect, 2026-12-04).** The user's decisions (questionnaire, 2026-12-04),
beyond brief 40's P1/D1: projector None under a repo main model is really none (`no-mmproj = true`);
the projector is a **free pick** among every projector file of the main model's repo; the draft is a
free pick among the repo's drafter sidecars (MTP, DFlash, DSpark, Eagle3) **and** its separate model
files; the instance profile entry's vision rows count a repo projector. This replaces brief 40's
19c K.1 to K.3 and (10)(d)'s "the draft has at most one source" rule. Engine facts, clone at
**v1.1.1** (`common/arg.cpp`, `common/download.cpp`, `common/preset.cpp`, `common/speculative.cpp`,
`tools/server/server-models.cpp`, that tag's lines):

| Fact | Source |
| --- | --- |
| No key names one projector file of an `hf-repo`: only `mmproj` (a path), `mmproj-url` (a URL) and `mmproj-auto` / `no-mmproj`; the automatic one is `find_best_sibling(all, primary, "mmproj")` and runs only while `no_mmproj` is false and neither `mmproj` nor `mmproj-url` is set | `arg.cpp` 2564-2586, 394-395; `download.cpp` 876-886 |
| `no-mmproj = true` in a preset is read as `mmproj-auto = false` (a negated spelling inverts the value) | `preset.cpp` 263-277 |
| `no_mmproj` gates only the automatic download: a set `mmproj` path is still loaded by the child, while the router's capability read skips it | `arg.cpp` 394; `server-context.cpp` 1250; `server-models.cpp` 384 |
| `mmproj-url` downloads to `mmproj` when that is set, else to `<LLAMA_CACHE>/<last URL segment>`, a flat name two repos' `mmproj-F16.gguf` would share | `arg.cpp` 495-505, 524-530, 337-341 |
| A URL download sends a HEAD each load: same ETag or a failed HEAD keeps the file; a changed ETag **deletes the file at that path** and downloads again; parent folders are created | `download.cpp` 354-404 |
| The bearer token goes with a URL download only when the URL's scheme, host and port are the model endpoint's and the token starts `hf_` (`hf_oauth_` does); the node's token is withheld when `HF_TOKEN`, `MODEL_ENDPOINT` or `HF_ENDPOINT` is inherited | `arg.cpp` 420-434; `crates/core/src/launch.rs` `HF_GUARD_VARS`, `instance_hf_token` |
| `model-draft` sets the draft's path **and** its `hf_file`; beside `hf-repo-draft` the file is matched exactly in the repo's tree (its shards with it), downloaded into the HF cache, and the sidecar search is off; llama.cpp's own router reads the pair the same way (`LLAMA_ARG_SPEC_DRAFT_HF_REPO` + `LLAMA_ARG_SPEC_DRAFT_MODEL`) | `arg.cpp` 4348-4354, 559-565, 647-651; `download.cpp` 846-856; `server-models.cpp` 799-816 |
| With no `spec-type`, the type is inferred from the draft GGUF **before** the downloads run, on the path as written: a repo file is not on disk yet, so nothing is inferred and no speculator runs (no default to `draft-simple`) | `arg.cpp` 587-594, 712-735; `speculative.cpp` 3343-3354 |
| A same-repo `hf-repo-draft` with no file and no matching sidecar loads the full model at the tag as the draft | `arg.cpp` 647-651 (brief 40 section 0) |
| Drafter kinds by file-name keyword: `mtp-`, `dflash-`, `eagle3-`, `dspark-`; `spec-type` names `draft-mtp`, `draft-dflash`, `draft-eagle3`, `draft-dspark`, `draft-simple` (a plain model); a DFlash-family type must match the draft's head | `download.cpp` 696-702; `speculative.cpp` 2937-2942, 3380-3398 |

**(a) Projector from the repo: options.**

| | Keys written | Cost and risk |
| --- | --- | --- |
| A | `mmproj-url = https://huggingface.co/<repo>/resolve/main/<file>` alone | the file lands at `<LLAMA_CACHE>/<basename>`: two repos' same-named projectors overwrite each other at every ETag change, and two children of one router can race on one file. Rejected |
| **B** | `mmproj-url` as in A **and** `mmproj = <models dir>/mmprojs/<org>/<repo>/<file>` | no patch; the manager binds the pair (b); the file lands where `pai`'s download layout puts projectors (`mmprojs/<org>/<repo>`, `crates/app/src/hf.rs` module header), becomes a node file the walk lists, and `mmproj` being set opens every existing vision gate unchanged. Cost: a derived-path rule in `pai-core` used by the bff and the manager; a later `[Node] ModelsDir` change leaves saved pairs on the old folder until re-saved |
| C | a patched engine key (`mmproj-hf-file`, our name) resolved in the main repo through the HF cache | one key, the cache's revision, offline and lock handling; cost: a fifth patch on `arg.cpp`/`download.cpp`, refreshed at every release, and if it is ever dropped the router refuses the whole `models.ini` (unknown key, `server-models.cpp` 415) |

**Recommended: B** (preference: no new patch, and the user dropped patches 0002 to 0004 for upkeep;
C is the cleaner wire if the user would rather carry a patch). `resolve/main` follows the branch the
way `hf-repo` follows its refs (preference; a commit would pin the file).

**(b) Keys and the manager's rules (every write path of the pool: `write_file` and `create_model_profile`, both through `check_contents`; judged on the sections the write changes, `unchanged_in` against the file on disk, so a pair left stale by a `[Node] ModelsDir` change blocks no other save).**
- `no-mmproj` (`true` or absent; `true`/`false` read) and `mmproj-url` join `WEB_MODEL_PROFILE_KEYS`
  and `MODEL_PROFILE_STAY_KEYS`; `mmproj-url` joins `MODEL_PROFILE_TEXT_KEYS`; `spec-type` moves from
  `MODEL_PROFILE_KEYS_NOT_ON_WEB` to `WEB_MODEL_PROFILE_KEYS` (the web writes it with a repo draft
  file, (d)). `pai-app`'s `ModelProfile` gains `no_mmproj` and `mmproj_url`, read in `from_keys` and
  emitted by `render_section` beside `mmproj` (`no-mmproj = true` only when set), so a `pai` save keeps
  them; the pin test names both. `pai` needs no new command: its download keeps writing local paths.
- New `pai-core` functions, one copy each: `hf::resolve_url(repo, file)` (fixed
  `https://huggingface.co/`, each path segment percent-encoded, RFC 3986 unreserved kept),
  `hf::parse_resolve_url(value) -> (repo, file)` (exactly that shape: no port, userinfo, query or
  fragment; `valid_repo_id`, `safe_repo_path`, `.gguf`, then re-built and compared byte for byte),
  `hf::projector_dest(models_dir, repo, file)`, and `hf::drafter_kind(path)` (the four keywords, Eagle3
  included; `Sidecar` and `pai`'s `--draft` stay as they are).
- Manager rule, keyed `model-profile-bad-projector-url` `[value]`: a set `mmproj-url` must parse, and
  `mmproj` beside it must equal `projector_dest(<node models dir>, repo, file)`; `mmproj-url` without
  `mmproj` is refused. Why in the manager: `pai` writes through it too, and an unbound pair would let a
  `pai` member make the instance's account fetch a file into any path it can write, deleting what was
  there (the ETag fact). The URL to `pai` members is no more than `hf-repo` already gives.
- Left out, said: no manager rule on `model-draft` beside `hf-repo-draft` (a `pai` member can already
  name any local draft path; the bff's listing check below is the web's bound).

**(c) `GET /api/hf/files` additions (pure, `build_listing` / `document`).**
- Document level `projectors: [{file, size, sha256, url}]`: every unsplit `.gguf` whose **file name**
  (not its folder) holds `mmproj`, the rule `is_model_file` and `drafter_kind` read, so each file of
  the tree is in exactly one of `files`, `projectors` and `drafters` (a split projector is left out:
  `mmproj-url` downloads one part); `url` from `resolve_url`, sorted by path. The browser sends `url`
  back as it came. The engine's automatic pick matches the whole path (`download.cpp` 659-660), but no
  automatic pick runs here: the projector is a free pick written as `mmproj-url` (a).
- Document level `drafters: [{file, kind, specType, shards, size, sha256}]`: every first shard whose
  file name holds a drafter keyword (`drafter_kind`), sorted by `file`; `kind` `mtp|dflash|dspark|eagle3`
  (the engine's sidecar names, `download.cpp` 696-702), `specType` `draft-<kind>` (`speculative.cpp`
  74-78; `draft-dflash` runs every DFlash-family head, 3395-3398). A separate draft model is one of
  the existing `files` rows, with no rule telling a small model from a main quant: the user picks any
  row as the draft, its `specType` `draft-simple` stated in the contract, not a field. `sha256` is the
  tree's `lfs.oid`, as for the rows (a non-LFS file would carry its git blob id; a `.gguf` is LFS).
- Each row's `sidecars` gains `drafter: {kind, file} | null`, what llama.cpp pairs with that row at its
  tag: for each kind, `find_best_sibling(files, <row's primary>, <keyword>, <row's tag>)`, the mirror
  `build_listing` already runs for the row's MTP, DFlash and DSpark (`download.cpp` 633-694, 882), so
  it falls back to the closest quant bits when no file carries the exact tag; the first kind with a
  pick in llama.cpp's order MTP, DSpark, DFlash, Eagle3 (`arg.cpp` 567-583); `file` is the first shard
  of the pick's split. `null` when no kind has a pick, or when the pick matched its keyword only in a
  folder name (it is then no `drafters` entry, and the save (d) would type it `draft-simple`). For
  preselecting only: a save writes the file explicitly, so no engine guess is left (d).

**(d) The bff's save (touched keys only, as 38K; one listing read and one walk per save).**
- Projector: a body that sets a non-empty `mmproj-url` must not set `mmproj` (422
  `model-profile-bad-source` `field` `mmproj`); the bff writes `mmproj = projector_dest(walk dir, ...)`
  itself (`ModelFilesReply.dir`). The URL must be the `url` of a `projectors` entry of the section's
  `hf-repo` repo, judged whenever `hf-repo`, `model` or `mmproj-url` is touched, so a held URL of
  another repo or under a file main model blocks the save: 422 new
  `model-profile-projector-not-in-repo` `[repo, file]` `field` `mmproj`. Clearing `mmproj-url` clears
  the bff-written `mmproj` with it. `no-mmproj = true` beside a set `mmproj` or `mmproj-url` is 422
  `model-profile-bad-source` `field` `mmproj` (the child would load it while the router reports none).
- Draft: `model-draft` beside `hf-repo-draft` is now allowed and means a file of that repo; the walk
  check runs on `model-draft` only without `hf-repo-draft`. With a file: `hf-repo-draft` is the bare
  repo id (parse_spec, a tag is dropped by the web), and the file must be a `drafters` entry or a
  `files` row's file, else 422 new `model-profile-draft-not-in-repo` `[repo, file]` `field`
  `model-draft`; it must not be the main model's primary (same repo id: `hf-file`, else the listing's
  default at the `hf-repo` tag), else 422 new `model-profile-draft-is-model` `[file]` `field`
  `model-draft`; the `draft-*` entries of `spec-type` must be exactly the file's `specType` (n-gram
  entries kept), else 422 new `model-profile-draft-spec-type` `[spec-type, expected]` `field`
  `model-draft`. A same-repo `hf-repo-draft` with **no** file is 422 new
  `model-profile-draft-needs-file` `[repo]` `field` `hf-repo-draft` (the loaded-twice danger, closed by
  never letting the engine guess in the main repo). Another repo with no file keeps (10)(d)'s
  `repo_is_listed` rule.
- Each new key: `checks.rs`'s list, `Refusal::text`, `cli.toml` and `fe/src/strings/en_US.json`
  (`api-<key>`; the designer revises brief 40's texts and keys to this).

**(e) `pai`'s readers of a draft or projector path.** A `model-draft` beside `hf-repo-draft` is a
repo path, not a node file: `linked_files` (`model-profile delete --delete-files`) must skip it (as
written it would resolve against the cwd), and `gguf.rs`'s draft header read must not open it; the
benchmark's draft-off (`bench/spec.rs` 831) must unset `hf-repo-draft` too, or the engine guesses a
draft. A url projector's `mmproj` is a real node file after the first load and stays deletable.

**(f) The instance profile entry.** `FROM_MODEL` (`InstanceProfileModelEntry.tsx` 196) adds `hf-repo`
and `no-mmproj`; the vision rows open while `mmproj` is set (a url projector sets it, so (a) B needs
nothing more) or `hf-repo` is set and `no-mmproj` is not `true` (llama.cpp's own pairing; the entry
reads no listing, so a repo with no projector opens rows that do nothing, accepted).

**Trust boundaries.** Browser to bff: session, `pai` member, body keys filtered, every repo value bound
to the cached listing (fetched with the node's token, fixed endpoint, no redirect) and every node path
to the walk. bff to manager: the `As` methods; the manager binds `mmproj-url` to huggingface.co and its
download path to `mmprojs/<org>/<repo>/` under the node's models folder, failing closed with a keyed
refusal. Instance to huggingface.co: https to a fixed host; the token goes only there (llama.cpp's
endpoint check, and none at all under a mirror variable). An attacker with a session can make the
instance fetch any public or token-reachable huggingface.co file into that file's own place, as
`hf-repo` already lets them; not another host, path or file (the path is a one-to-one function of the
URL; on Windows two files of one repo differing only by case would share one path, accepted). A hostile
Hugging Face answer: names held to `safe_repo_path` and `.gguf`, URLs built by us.

**Slices, in order.**
1. **19c-K1 (core and manager):** the four `pai-core` functions, the key lists, the manager rule, `pai`'s
   two fields and the strings. Done when: `resolve_url`/`parse_resolve_url` round-trip and refuse
   `http`, another host, a port, a query, a fragment, `..`, an encoded `/`, a non-`.gguf` file; the
   manager refuses a bad pair, a URL without `mmproj` and a wrong `mmproj` on both write paths with
   nothing written, and writes a good pair; the pin test names `no-mmproj` and `mmproj-url`.
2. **19c-K2 (listing):** `projectors`, `drafters`, `sidecars.drafter`. Done when a fixture tree with
   two projectors (one split), all four drafter kinds, a split drafter and an unsafe name answers
   exactly the expected entries.
3. **19c-K3 (bff save):** (d). Done when each refusal holds with no manager write asked, a projector
   pick writes `mmproj-url` with the walk-derived `mmproj`, clearing it clears both, a sidecar and a
   separate-model draft save with their `spec-type`, and 38K's "both draft keys refused" test is
   rewritten to the new rule.
4. **19c-K4 (`pai` readers):** (e). Done when `linked_files` lists no file for a repo draft, and the
   benchmark's draft-off unsets both draft keys.
5. **19c-F (web):** brief 40 revised by the designer to this design, with (f).
6. **19c-R (one real load on the node, the user's GPU go-ahead):** before the step closes.

**Unverified (needs one real load each):** `no-mmproj = true` in a preset beside `hf-repo` (no
projector fetched, the router's `/models` shows text only); `mmproj-url` with `mmproj` under the router
(download to the derived path by the instance's account on Linux and Windows, the HEAD on the next
load, a gated repo with the node's token); `hf-repo-draft` with a repo `model-draft` and its
`spec-type`, for an MTP sidecar and for a separate small model (`draft-simple`); Eagle3 never ran. The
derivations above are read in source, not run.

### One models folder for every engine (user, 2026-11-21): accepted (user, 2026-11-21), `/var/lib/private-ai/models`

**Status**: installed on this node on 2026-12-03 with the migration (framework at 83679d3f, llama.cpp
1.1.0+pai3), `[Node] ModelsDir = /mnt/data/llama.cpp`; Windows ran in CI only.

The user's words (2026-11-21, translated): one models folder per node shared by every engine
(llama.cpp now, Strata later), and `[Server] ModelsDir` leaves the server profiles ("unica e basta").
No migration of existing folders (pre-release). `StateDir` is untouched.

**What exists.** A model folder is a server profile key: `ServerConfig.models_dir`, rendered by
`render_for`, refused for a `;` in `checks.rs` (line 412), served by the bff's key list
(`crates/bff/src/server.rs` 289), shown in the GUI's Server tab and set by `pai`. An unset one becomes
the engine's folder under the manager (`launch::with_instance_defaults`, from
`paths::instance_models_dir()`: Linux `/var/lib/llama.cpp/models`, Windows
`%ProgramData%\llama.cpp\models`), else `server_cfg::default_models_dir()` (`~/.llama.cpp`, macOS and
a tree build). It reaches llama-server only as `LLAMA_CACHE` (`launch.rs` 200), so it is also where an
`hf-repo` download lands. The engine's packages create the folder: Linux `llama.cpp.conf` tmpfiles
`d /var/lib/llama.cpp/models 0755 private-ai private-ai` (`system_files.rs` 115), Windows
`llama.cpp.wxs` `EngineDataModels` (SYSTEM and Administrators full, ALL SERVICES `S-1-5-80-0` modify,
Users read). The shipped `server@default.ini` sets `ModelsDir = /var/lib/llama.cpp/models` (Linux).
A GUI download runs as the desktop user into the folder, which on Linux that user cannot write today.

**(1) The folder, owned by the framework.** One function, `pai_core::paths::models_dir()`, replacing
`instance_models_dir()` and `default_models_dir()`; `PRIVATE_AI_DATA_ROOT` redirects it to
`<root>/models` for the tests.

| OS | Path | Created by | Owner and rights |
| --- | --- | --- | --- |
| Linux | `/var/lib/private-ai/models` (user, 2026-11-21) | `private-ai-framework-core`, a tmpfiles.d entry `private-ai.conf` applied by its postinst as the engine's is today | `d /var/lib/private-ai :0751 private-ai private-ai -` (an existing home keeps its mode: "The home's mode" below), `d /var/lib/private-ai/models 2775 private-ai pai -` and `a+ /var/lib/private-ai/models - - - - d:group:pai:rwx` (tmpfiles.d(5): `d` adjusts an existing directory's mode, `a+` adds ACL entries): the instances' account `private-ai` writes (an `hf-repo` download), members of `pai` write (a GUI or `pai` download as themselves), setgid and the default ACL keep what either creates group `pai` and group writable, everyone reads as today's folder does |
| Windows | `%ProgramData%\private-ai\models` | the framework's MSI | SYSTEM and Administrators full, ALL SERVICES (`S-1-5-80-0`, every instance's virtual account) modify, the local group `pai` modify, Users read; removed only when empty |
| macOS | per user, `~/.llama.cpp` (today's default, unchanged) | nothing (`pai-config` creates it) | the user |

**Opening the service user's home.** `/var/lib/private-ai` is `private-ai`'s home (sysusers entry) and
today a `StateDirectory=` of the instance template with `StateDirectoryMode=0750`, which systemd
re-applies to every listed directory at each instance start (systemd.exec(5), "The innermost specified
directories will have their access mode adjusted"): a 0751 set by tmpfiles would be undone at the next
start. So the template lists only the data root, `StateDirectory=private-ai/.local/share/private-ai`
(still 0750, still re-applied), and a new home's mode comes from the tmpfiles line above, 0751. The
models folder must never be a `StateDirectory=` either: systemd would chown it back to
`private-ai:private-ai` (same page, the recursive ownership change), dropping the group `pai`.

**The home's mode** (user, 2026-12-03: an existing mode is left alone; never remove a bit). The
tmpfiles line's mode is `:0751`: `:` applies it only when the folder is created (tmpfiles.d(5);
systemd 252, its NEWS). The packages are built and documented on Ubuntu 26.04 (systemd 259); an older
systemd than 252 is not supported by this line (what it does there is not checked). After it, the
core's `.deb` postinst and rpm `%post` run `chmod o+x /var/lib/private-ai`, which only adds: the 0750
an earlier instance start left becomes 0751, 0755 stays 0755, and an admin's 0700 becomes 0701 at the next
core install. Rejected: `0751` (narrows 0755 at each boot), an omitted mode (tmpfiles.d(5): 0755
for a new folder, listable), an `o::x` ACL line (replaces the `other` entry, so narrows).

| Event | 0755 home (this node) | 0750 home |
| --- | --- | --- |
| core install or upgrade | 0755 | 0751 |
| boot, any `systemd-tmpfiles --create` | 0755 | unchanged |
| instance start, llama.cpp's unit with F4b | 0755 | unchanged |
| instance start on an older unit (`StateDirectory=private-ai ...`, 1.1.0+pai2) | **0750** | 0750 |

The last row is the behaviour up to 1.1.0+pai2 (this node runs 1.1.0+pai3 since 2026-12-03: the old
unit's last stop set 0750 once more, put back to 0755 by hand, and the new unit leaves it) and no framework package can stop it: llama.cpp's package first (the
install order of the reslice), then the core. The data root `.local/share/private-ai` is still a
`StateDirectory=` at 0750, so systemd re-applies that at each instance start even where an admin opened
the tree: the snapshots under it are reachable by others until the next start only. What an admin
opens is the admin's choice, and nothing but that start closes it.

What 0751 exposes and what stays private:

- **Exposed**: any local user may *traverse* the home, not list it; an entry is reachable only by a
  name already known, and then only as far as that entry's own mode allows. The models folder is
  meant to be read (as `/var/lib/llama.cpp/models` 0755 is today). Other entries llama.cpp or the
  framework create in the home with the default umask (0755 folders, 0644 files) become readable to
  anyone who guesses the name; today that is an earlier `LLAMA_CACHE` default `~/.llama.cpp`, model
  files only. Any future file holding a secret must not sit loose in the home.
- **Private**: the data root `.local/share/private-ai/` (0750, re-applied at each start), with every
  instance's state folder and conversation snapshots under `state/<id>`; the home's listing; nothing
  else of the manager's lives there (its files are in `/etc/llama.cpp`, `/etc/private-ai`, root only).
  The parents `.local` and `.local/share` are created by systemd for the data root with its default
  mode (unverified: the slice checks it on a real start; 0755 there shows only that the data root
  exists).

The default ACL replaces a unit-wide `UMask=0002`: only what is created in the models folder becomes
group writable, so a `pai` member can delete what an instance downloaded while the instance's other
files keep today's modes. A later engine runs as `private-ai` too, or
reads by the world-readable mode. The engines' folders (`/var/lib/llama.cpp/models`,
`%ProgramData%\llama.cpp\models`) are no longer created; an existing one is left alone (no migration).

**(2) `ModelsDir` leaves the server profiles.**

| Option | What a file still holding `ModelsDir` does | Verdict |
| --- | --- | --- |
| **A. Dropped from `ServerConfig`**: read past, never rendered, so the line vanishes at the next save | Loads; the key changes nothing; gone after a save | **Recommended**: no save is blocked by an old line |
| B. Refused by the manager on a server file write | Every save of that profile fails until the line is removed by hand | Rejected |
| C. Kept and ignored | The form shows a key that does nothing | Rejected |

Per component with A: `pai-core` drops the field, `models_dir_or_default`, the `ModelsDir` entry of
`checks.rs`' `;` rule and the models half of `with_instance_defaults`; `launch` sets `LLAMA_CACHE` to
`paths::models_dir()` always; `server_control::dirs_left_unset` keeps only `StateDir`. The bff drops
`ModelsDir` from its key list (a body carrying it is filtered like any unknown key; the read no longer
answers it). `pai` refuses `server set ModelsDir` as an unknown key. The GUI's Server tab loses the
field; the Models tab's scans, Browse, downloads and the hardware window read `paths::models_dir()`
(`server_cfg::models_dir` goes). The import of an earlier `server.ini` drops the line by rendering.
The shipped defaults lose `ModelsDir`. A model profile's `model` stays a path anywhere (absolute or
relative to the instance's directory): only where the framework puts and lists files is fixed.

**(3) The picker's M3 amended.** `ModelFilesAs` lists the one models folder alone
(`paths::instance_models_dir()` until F1 introduces `paths::models_dir()`; slice order of 2026-11-23: M3
before F1), which supersedes
decision 2 of (8): `{"source":"local","dir":"/abs","files":[...],"truncated":false,"error":null}`, same
file rows. The manager keeps the walk (the bff could now read the folder itself, but the hub of step 14
lists a node's folder through the manager, so one path serves both).

**(4) Slices** (each test first; before M3; superseded on 2026-12-01 by (6)).

- **F1. `pai-core`.** `paths::models_dir()` (introduced here, replacing `paths::instance_models_dir()`,
  which M3's listing uses until then), `ServerConfig` without `models_dir`, `LLAMA_CACHE` from it, and
  `ModelFilesAs` pointed at it. F1, F2 and F3 ship in one build and one deploy. Done when: a server file holding `ModelsDir` loads and its render has no `ModelsDir` line;
  `LLAMA_CACHE` equals `paths::models_dir()` whatever the file says; the redirected root gives
  `<root>/models`; `checks.rs` no longer names `ModelsDir`.
- **F2. The clients.** The bff, `pai`, the GUI and the manager callers. Done when: the bff's server read
  has no `ModelsDir` and a body with it saves a file without it; `pai server set ModelsDir x` is refused
  as unknown; the GUI's Server tab has no models field and the Models tab scans `paths::models_dir()`.
- **F3. Packaging.** `-core`'s tmpfiles entry (a new home 0751, the models folder 2775 and its default
  ACL) and postinst, the instance template's `StateDirectory=` reduced to the data root, the engine's
  models line removed, the shipped defaults without `ModelsDir`; the framework MSI's folder and SDDL,
  `llama.cpp.wxs` without `models\`. Done when: the package content tests show the three tmpfiles
  lines, a `StateDirectory=` that no longer lists `private-ai` alone, and no `/var/lib/llama.cpp/models`;
  on the user's install, `stat` shows the home's mode unchanged by an instance start, at least 0751, and the models folder
  `drwxrwsr-x private-ai pai`; the MSI text checks show the
  new folder's SDDL with `pai` and `S-1-5-80-0` modify.
- **M3** as amended in (3) is built before F1 (order of 2026-11-23); F1 only repoints its folder.

**(5) Decisions (user, 2026-11-21).** 1. Linux path `/var/lib/private-ai/models`, the service user's
home opened to 0751 as above (amended 2026-12-03: at least that, an existing mode is kept) (the architect had recommended `/var/lib/private-ai-models`). 2. The
instances and the members of `pai` write. 3. macOS keeps the per-user `~/.llama.cpp`.

**(6) Amendment (user, 2026-12-01): a node setting, filled by UL0's migration, in UL0's deploy.**
Re-evaluated for 2.99.2. "No migration" no longer holds, because 2.99.1 is released and this node's
`server@default.ini` sets `ModelsDir = /mnt/data/llama.cpp`. A fixed path would move where downloads
land (`LLAMA_CACHE`) and what the picker lists, and the models already on disk would be left out.
Absolute `model` paths would still load. So there is still one folder per node, shared by every
engine, but it is now a node setting rather than a fixed path. It replaces (1)'s fixed path and
(4)'s slices. The rights of (1) apply to the default folder only. A folder the administrator names
keeps the rights it already has, as `ModelsDir` did.

- **The setting**: `[Node] ModelsDir` in `manager.ini`, beside `bff.ini`.
  - Paths: `/etc/private-ai/manager.ini` (root 0644: a path, no secret) and
    `%ProgramData%\private-ai\config\manager.ini`. This is the file the monitoring design names
    for `[Metrics]`, so there is still one manager file.
  - Writers: the administrator by hand, or the migration below. No web edit in 2.99.2.
  - Reader: the manager, and `run-instance` at each launch (amended in (7)).
  - Unset or no file: the per-OS default (Linux `/var/lib/private-ai/models`; Windows
    `%ProgramData%\private-ai\models`; macOS unchanged, `~/.llama.cpp` per user, no manager).
  - Validation: a relative path, an empty path or a `;` is logged with its key, and the manager
    uses the default. That fails safe: downloads go to a folder the package created, never a path
    the manager made up. The manager never creates or re-permissions a folder the administrator
    named.
- **Who reads it**:
  - `launch` sets `LLAMA_CACHE` from it. `ModelFilesAs` lists it.
  - A new plain read `ModelsDir()` (D-Bus, the pipe and `ManagerClient`, no guard, the path only)
    answers it to `pai`. Bump the protocol together with UR's bump.
  - IP7a's read of the instance's server profile `ModelsDir` becomes this read, with IP7a's rule
    unchanged: a **failed call** (no manager, a transport error, a manager without the method) is an
    error, and nothing is written. A refused **value** is not a failed call: see (7). `pai`'s download, scan and
    `delete --delete-files` use it.
  - `hf.rs` and `model_profiles.rs` stop pinning `ModelsDir` into the server profile
    (`set_server_key("ModelsDir", ...)`).
  - The bff gets the folder only through the manager (`ModelFilesAs` `dir`), as today.
- **The migration**: step 1b of UR's migration, at the same manager start, after the backups of
  step 1 (they already copy every `server@*.ini`) and before the map. Only when `manager.ini` has
  no `[Node] ModelsDir` and at least one server profile still has a `ModelsDir` line:
  1. Take each server profile's effective folder. An unset one is the engine's old folder
     (`/var/lib/llama.cpp/models`, `%ProgramData%\llama.cpp\models`), which is what its
     instances ran with.
  2. If the folders agree, write that value.
  3. If they conflict, write the folder of the server profile that the instance `default` runs
     (through its instance profile's `ServerProfile`). Log the conflict naming each profile and
     its folder; the manager's log is where the deploy is checked.
  4. Step 3's render of every `server@*.ini` then drops the line (option A of (2)), so the
     condition is false at the next start. No line anywhere: see the hole closed in (7).

  The restore script also removes `manager.ini`'s `[Node] ModelsDir` (the old manager ignores it).
  On a stock install the shipped `server@default.ini` sets `/var/lib/llama.cpp/models`, so that
  node keeps its folder. A new install has no line anywhere and gets the default.
- **What changes in (1) to (4)**:
  - The GUI parts are gone with `pai-config`.
  - The engine's `/var/lib/llama.cpp/models` tmpfiles line and `models\` in `llama.cpp.wxs` stay
    until a llama.cpp release, since a node setting may name them. tmpfiles `d` never removes an
    existing folder.
  - (2)'s option A stands.
  - IP7a's `ModelsDir` failure class goes, because the server profile no longer holds the folder.
- **Slices**: F1a (`000d1c44`: the parse, the default, the pure fill) is built. The rest is (7).

**(7) Reslice of F1b to F4 (2026-12-02), installable at each step.** Line numbers are those of
`abb9868f`. What the code says, and what it corrects above:

- **A web save rebuilds the whole server profile.** `body_to_file` (`crates/bff/src/server.rs` 460 to
  486) starts from an empty config and fills it from `FIELDS`, so taking `ModelsDir` out of `FIELDS`
  makes the next web save of any profile delete its line. That slice must not be installed before
  the fill has run.
- **The launch render is `render_for` of the config** (`service.rs` 5418) and is half of the applied
  digest. Once `render_for` drops the line, every instance reads `pendingRestart`. So it ships in
  UL0's deploy, whose restart clears it.
- **The picker lists `paths::instance_models_dir()`** (`service.rs` 3844), never a server profile's
  `ModelsDir`. Today it does not list a custom folder. "The same files as before" in (6) was wrong:
  after the fill it lists the filled folder.
- **macOS keeps its key.** `ServerConfig` is also the per-user `server.ini` of `Direct`, and the user
  said "macOS unchanged". So **`ServerConfig.models_dir`, its check (`checks.rs` 580, `server_cfg.rs`
  559, 609), the seeds (`hf.rs` 1846, `model_profiles.rs` 1414, 1748) and `pai server set
  --models-dir` stay, for `Direct` only.** Under the manager the key is read past and not rendered.
  This replaces F1b's "ServerConfig without `models_dir`" and most of its 35 files.
- **Who reads the file**: the manager, and the manager's own `run-instance` at each launch, so a hand
  edit applies at the instance's next start, without a render change. Both may: `/etc/private-ai` is
  0755 and the file 0644; on Windows NT SERVICE\ALL SERVICES has read on `config\`
  (`private-ai-framework.wxs` 264) and users have none, hence `ModelsDir()` for `pai`.
- **The fill had a hole.** `fill_folder` answers `None` when no profile has a line, but such a node
  ran on the engine's old folder, which the new default would orphan (Windows ships no line). The
  fill's caller writes `instance_models_dir()` then, when that folder exists and is not empty.

**The rule until UL0** (under the manager): the node setting when `manager.ini` has the key (a refused
value gives the default folder, logged); else the server profile's `ModelsDir`; else
`instance_models_dir()`. No `manager.ini` exists before the fill, so F1b to F3a change nothing on
an installed node.

In order, each leaving every crate green:

1. **F1b** (`pai-core`). `paths::manager_ini()`; in `node_config.rs` (52) a form of the parse that
   answers `None` when the key is absent; `instance_command` (`launch.rs` 303 to 311) puts the
   setting over `cfg.models_dir`. `launch_command` (211) is untouched. Done when: an instance's
   `LLAMA_CACHE` is `/x` with the setting `/x` and the profile `/y`; `/y` with no file or no key;
   the old folder with neither; the default with a refused value.
2. **F2a** (`pai-manager`). `model_files` (`service.rs` 3844) walks the setting, else
   `instance_models_dir()`. Done when: both cases list their folder; a refused value lists the
   default and the log carries `node-models-dir-refused`.
3. **F2b** (`pai-core` client, `pai-manager`). Plain `ModelsDir()` on D-Bus (beside `dbus.rs` 563),
   the pipe (`pipe.rs` 142, 452, 874), `client.rs` (beside 995, with its default body, so no fake
   of another crate changes) and both transports (`client/dbus.rs` 902, `client/pipe.rs` 1092). It
   answers the setting's folder, the default folder for a refused value (the one the instances
   launch with and the picker lists, so `pai` downloads where they read), or the empty text when
   the key is absent. It logs nothing: it is ungated, so a notice would let any local caller fill
   the journal; the gated `ModelFiles` carries the notice. Additive: no protocol
   bump of its own. Done when: both transports answer `/x`, empty with no file, and the default with a
   refused value, with no log line from the call; the service
   manager and polkit are not asked.
4. **F3a** (`pai-app`, `pai-cli`). `server_cfg.rs` `effective_models_dir` (64) and `models_dir` (115)
   take the manager's answer first, then today's rule; callers `cli.rs` 1304 (delete) and 1389
   (download). Done when: with a fake manager answering `/x` the download lands under `/x` and the
   prune uses `/x`; empty falls to the profile's folder; a failed `ModelsDir()` call exits non-zero and
   writes nothing; a refused value downloads into the default folder the call answers; `Direct` never asks.
5. **F4a** (`xtask`, `installer`; decided 2026-12-02).
   - **Linux files**: `xtask/src/linux/system_files.rs` (a new file `usr/lib/tmpfiles.d/private-ai.conf`
     in `files()`, owner Core; `deb_create_tmpfiles` takes the name; the core's `.deb` postinst runs it
     right after `systemd-sysusers private-ai.conf`, which creates `private-ai` and `pai`, and keeps the
     engine's entry; the core's rpm `%post` runs `systemd-tmpfiles --create private-ai.conf || :` after
     its sysusers line), `linux/package.rs` or `components.rs` only if the rpm's `%files` does not take
     the file by name. Tests look for the header and exactly these lines:
     `d /var/lib/private-ai :0751 private-ai private-ai -`,
     `d /var/lib/private-ai/models 2775 private-ai pai -`,
     `a+ /var/lib/private-ai/models - - - - d:group:pai:rwx`; for the owner Core and the path in
     `the_system_files_go_to_their_directories_in_their_packages`; for sysusers before tmpfiles in
     both scripts; for the engine's two lines unchanged.
   - **Checked with systemd 259** (a run of the three lines in a temporary folder, twice, as a user in
     `pai`, umask 022): 0751, `drwxrwsr-x ... pai`, and what is then created there is group `pai` and
     group writable. Not checked as root with `private-ai` as the owner.
   - **Windows files**: `installer/private-ai-framework.wxs` only (`MACHINEMODELSFOLDER`, `Name="models"`
     under `MACHINEDATAFOLDER`; a component `MachineDataModels` with its own fixed GUID, in `Main`).
     Its `CreateFolder` holds two elements. The core `PermissionEx` has
     `Sddl="D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)(A;OICI;0x1301bf;;;S-1-5-80-0)"`.
     `util:PermissionEx User="pai"` sets to `yes`: `Read`, `CreateFile`, `CreateChild`,
     `ReadExtendedAttributes`, `WriteExtendedAttributes`, `Traverse`, `ReadAttributes`,
     `WriteAttributes`, `Delete`, `ReadPermission`, `Synchronize` (the rights of 0x1301bf, modify);
     `Inheritable` stays at its default `yes`. No `GenericRead` (the reference says it fails).
   - **Why not the SDDL**: it could name the group as `<[%COMPUTERNAME]\pai>` (FormattedSDDLText),
     but the account must exist when the object is secured (MsiLockPermissionsEx table), folders are
     created at 3700 (suggested InstallExecuteSequence) and Util's `ConfigureGroups` is only ordered
     before `InstallFiles` (4000): a first install could end in error 1943. `util:PermissionEx` is
     applied by `SchedSecureObjects`, after `InstallServices` (5800), so after the group.
   - **Why the two combine**: Util reads the folder's DACL, sets this one trustee's entry and writes it
     back keeping it protected (`secureobj.cpp`: `SetEntriesInAcl` with `SET_ACCESS`, the
     `SE_DACL_PROTECTED` test), so a repeat adds no second entry. MSI forbids `MsiLockPermissionsEx`
     only beside `LockPermissions`, and Util has its own table. On a repair `CreateFolders` may re-apply
     the SDDL and Util then adds `pai` again; on an upgrade the group is never removed
     (`RemoveOnUninstall="no"`), and a folder holding models outlives the uninstall.
     The Util sources read are WiX `main`, not the pinned 7.0.1.
   - **MSI tests** (`xtask/src/common/msi_tests.rs`): the tree is `config` and `models`
     (`data_dirs`, and the count in `the_machine_data_tree_is_under_programdata`); `folder_dacl`
     counts `PermissionEx` children and must count the core one by namespace; new: the SDDL's grants,
     and one `util:PermissionEx` on the folder with exactly those rights for `pai`.
   - **To check on Windows or in CI** (nothing here has run): `wix build` with ICE validation; after the
     install, the repair and an upgrade, `icacls %ProgramData%\private-ai\models` shows `pai` (OI)(CI)(M)
     once, ALL SERVICES (M), Users (RX), no inherited entry; the silent uninstall removes it when empty.
   - Sources: [util:PermissionEx](https://docs.firegiant.com/wix/schema/util/permissionex/),
     [PermissionEx](https://docs.firegiant.com/wix/schema/wxs/permissionex/),
     [Util's scheduling](https://github.com/wixtoolset/wix/blob/main/src/ext/Util/wixlib/UtilExtension_Platform.wxi),
     [secureobj.cpp](https://github.com/wixtoolset/wix/blob/main/src/ext/Util/ca/secureobj.cpp),
     [MsiLockPermissionsEx](https://learn.microsoft.com/en-us/windows/win32/msi/msilockpermissionsex-table),
     [FormattedSDDLText](https://learn.microsoft.com/en-us/windows/win32/msi/formattedsddltext),
     [sequence](https://learn.microsoft.com/en-us/windows/win32/msi/suggested-installexecutesequence),
     tmpfiles.d(5).
   - **On this node**: the home is 0755 (the user's `chmod -R +xr`, 2026-12-02) and stays so ("The
     home's mode"), except that an instance start before F4b's unit is installed puts it to 0750.
   - **F4a2** (user, 2026-12-03; `xtask/src/linux/system_files.rs`, `system_files_tests.rs`): the home
     line's mode `:0751`; `core_tmpfiles`' comment; after the core's own `systemd-tmpfiles --create`
     (not the engine's), the `.deb` postinst runs
     `if [ -d "$DPKG_ROOT/var/lib/private-ai" ]; then chmod o+x "$DPKG_ROOT/var/lib/private-ai" || true; fi`
     and the rpm `%post` `[ ! -d /var/lib/private-ai ] || chmod o+x /var/lib/private-ai || :`. Done
     when: the line test has `:0751`; both scripts hold that chmod after the tmpfiles call, the core's
     scripts alone, with no other mode (no `chmod 0751`) for the home; the unit test is unchanged.
   Done when: the Linux and MSI text tests above pass.
6. **F4b** (`xtask`, `crates/core/defaults/server@default.ini`; llama.cpp's package). The instance
   template's `StateDirectory=` (`system_files.rs` 183) reduced to the data root, the shipped
   default without its `ModelsDir` line (tests `system_files_tests.rs` 558, 1926, 2590). Done when:
   those tests say so. Until llama.cpp's package is installed, an instance start puts the home back
   to 0750; UL0's deploy already installs that package for the stop unit.
7. **F2c** (`pai-manager`, inside UR2, as step 1b). The fill and its write of `manager.ini`
   (temporary file and rename, other sections kept), called by the migration only. Done when: (6)'s
   fixtures; no line with a non-empty old folder writes that folder, with an empty or missing one
   writes nothing; a failed write stops the migration before any instance is stopped and any file
   is renamed; a resume after the write writes nothing.
8. **F3b** (`pai-cli`). Under the manager `server set --models-dir` (`cli.rs` 345, 431) is refused
   with a keyed text naming `manager.ini`, and `server show` (1005, 1141) prints the node's folder.
   Done when: the fakes show both, and `Direct` is unchanged.
9. **F3c** (`pai-bff`, `fe`; designer's brief first). `ModelsDir` out of `FIELDS` (`server.rs` 289)
   and `defaults` (145), and out of `ServerForm.tsx` (85, 114, 179, 306, 375, 1016) with its two
   strings. Done when: the read has no `ModelsDir`; a body carrying it saves without it; the form
   has no such field.
10. **F5** (`pai-core`, `pai-app`). Under the manager the profile's key is not used:
   `with_instance_defaults` (`launch.rs` 346) sets the folder always, `render_for(.., true)` writes
   no `ModelsDir` line and no hint (`server_cfg.rs` 656), `effective_models_dir` drops its fallback.
   With the key absent the folder is `paths::default_models_dir()`, in `launch`, `model_files` and
   `ModelsDir()` (a third crate, one line each). Done when: a profile holding `/y` gives
   `LLAMA_CACHE` the setting, or the default with none, and its render has no line; `Direct` renders
   as today.

**Deploys.** F1b, F2a, F2b, F3a and F4a are safe to install alone. F4b is safe but inert until
llama.cpp's package goes in. **F2c (with UR2), F3b, F3c and F5 are installed only together with UL0**.
So they are coded last, after every other slice meant to be deployed on its own, and the manager's
start calls the migration only from UL0's last slice; between F3c's commit and UL0's, main is not
deployed. After the deploy: `manager.ini` holds the folder the profiles named, the instances'
environment has that `LLAMA_CACHE`, and the picker lists that folder.

**Order against UL0** (from F2c on replaced by "Amendment: UR2, F2c, F3b, F3c, F5 and UL0 resliced"): F1b, F2a, F2b, F3a, F4a, F4b, then UR2 with F2c, then F3b, F3c, F5, then UL0
and the one deploy. Changed from "UR2, F2, F3, F4, UL0": the reads move before UR2, and the key goes
out after it.

### Tags on model profiles (user, 2026-11-22, `PLAN.md` "Tags on model profiles"): accepted (user, 2026-11-22), a side record

The requirement: a model profile (one section of `models.ini` or `models.ini.disabled`) carries tags,
shown as chips with suggestions as instance tags are (fe brief 15), for (1) labels and a filter on the
web Models page, (2) routing: the router (`PLAN.md` step 10 item 14) and the director (step 14) pick a
model by tag, (3) the model list the API offers to clients. After slice 17, before R4 and R5.

**What exists (checked 2026-11-22).**
- llama.cpp v1.0.0 (the tagged clone, `build/linux/llama.cpp`) has a native option: `--tags STRING`,
  "informational, not used for routing", env `LLAMA_ARG_TAGS` (`common/arg.cpp` 3006-3017;
  `tools/server/README.md` line 192), so `tags` is a known preset key (`common/preset.cpp`
  `get_map_key_opt`, 251-262; an unknown key throws, 325-332). The router lists it as `"tags"` in its
  model list (`server-models.cpp` 471-479, 2202), and a reload unloads a running model whose `tags`
  changed (`preset_options_for_compare`, 884-890, 949-958). **The user chose not to use it** (below).
- The manager hands llama-server only the per-instance render `models@<id>.ini`
  (`pai_core::assign::render`); macOS's configurator passes the user's `models.ini` itself
  (`crates/app/src/runstate.rs` 490).
- The manager's own records beside the pool: `assignments.ini` and `instances.ini`, readable by any
  client and written only by the manager (`service.rs` `read_only_file`, ~2787); a missing record reads
  as empty (`read_record`). An assignment key naming an id the pool does not hold renders nothing, and
  nothing prunes it today.
- Instance and server profile tags: one rule `checks::tags_rule` (at most 8, each 1..32 characters of
  `a-z0-9-`, no duplicate; read by `tags_list`), one refusal key `server-bad-tags`; the instance's own
  written by `SetInstanceTags` / `SetInstanceTagsAs` (`service.rs` `set_instance_tags`: `configure`,
  the `writing` lock, the rule before any read, one action record) and `PUT /api/instances/{id}/tags`,
  each chip saved at once (brief 15, 1).
- Model profiles have no create, rename or delete method in the manager: the GUI renames and deletes
  by writing the pool files whole (`crates/app/src/model_profiles.rs` `rename_with`, `delete`, through
  the manager's `WriteFile`); the web has no create or delete yet. A missing model profile answers
  `no-model-profile-named` (`crates/bff/src/model_profiles.rs` `not_found`, `SetModelProfile`).

**(1) Where the tags live: decided, a side record.** Options weighed: (a) llama.cpp's `tags` key (the
architect's recommendation: no new method, the tags travel with the section); (b) a framework key
stripped at render; (c) a comment line; (d) a side record. **The user chose (d)** (2026-11-22). What it
gains: llama-server never sees a tag, so a tag change is never a preset change (no restart, no unload
at a reload), and `models.ini` keeps llama.cpp keys only. What it costs: a new manager method and
route, and keeping the record in step with the pool's ids (below).

- **The record**: `model-tags.ini` in the engine's config directory (`paths::engine_config_dir`:
  `/etc/llama.cpp/`, `%ProgramData%\llama.cpp\config\`), beside `assignments.ini`; tags are per engine
  because the profiles are. One section per model profile id, as the pool spells it, with one key:
  `[qwen-27b]` / `Tags = coding,fast`. No `[*]` section (`*` is not a profile). A section with no tags
  is removed, not left empty. No package ships it: a missing record is no tags, and the manager's first
  write creates it with the mode and group of every served file (`write_served_file`); on Windows it
  inherits the config folder's ACL (users have no access). It joins `read_only_file`: any client reads
  it through `ReadFile` / `ReadFileAs`, no client writes it. Removed with the engine's tree only when
  that uninstall's checkbox is ticked, as the other records.
- **Matching**: a section matches a profile id in any letter case (the render's rule: one id is one
  profile), the first section wins.
- **The pool is the source of ids.** A section whose id is in neither pool file is an orphan: every
  reader ignores it, and the manager prunes orphans after every write of a pool file (`WriteFile` or
  `WriteFileIf` of `models.ini` or `models.ini.disabled`; `SetModelProfile` writes only
  `assignments.ini` and does not prune), under the same
  `writing` lock, before releasing it. So a delete (the GUI's, a future web delete) drops the tags, and
  a profile created later under the same id starts with none. A hand edit of the pool by root leaves an
  orphan until the next pool write (read as nothing meanwhile; a hand re-create in between inherits it:
  accepted, a label only).
- **Rename**: a pool write cannot tell a rename from a delete plus a create, so the renamer carries the
  tags: the GUI's `rename_with`, through the manager backend, reads the old id's tags first, writes the
  pool (which prunes the old section), then calls `SetModelProfileTags(new, tags)`. A failure between
  the two loses the tags of that profile, nothing else (a label; the GUI shows the error). The
  alternative, a `RenameModelProfile` method doing both under one lock, is not worth a new method
  while the GUI is the only renamer; a web rename, when one is designed, should take it.
- **Switch on/off** moves the section between the pool files; the id stays in the pool, so the tags
  stay. Tags of a switched-off profile are shown, as its other values are.

**(2) Grammar and checks.** `checks::tags_rule` unchanged, refusal `server-bad-tags` (args as today,
`field` `tags`), applied to the list before the record is read, so a refused list writes nothing. The
record is written by the manager only, as `Tags = a,b` (no spaces); readers parse it with `tags_list`.
A hand-written bad list in the record is shown as read (it is root's file), and replaced whole at the
next write. The charset excludes `;`, `#`, `,` and spaces, so no comment-marker or injection case
reaches a value; the record never reaches llama-server's argv or a shell.

**(3) Manager, `pai-core`, bff.**
- `pai-core` (`model_tags.rs`, pure, texts in and out, shared by manager, bff and the router):
  `tags_of(record, id) -> Vec<String>`, `set(record, id, tags) -> String` (the section's `Tags`
  replaced, or the section removed for `[]`, or appended with a newline first when the text does not
  end with one), `prune(record, enabled, disabled) -> String` (orphans dropped, other bytes kept).
- **`SetModelProfileTags(profile, tags)`** `(sas)`, and `SetModelProfileTagsAs(principal, profile,
  tags)` for the bff (the `As` rule: answered only to the bff's account for a current member of
  `pai`). Guarded as `set_instance_tags`: `configure`, `writing` lock, one action record. Refusals:
  `server-bad-tags`; `no-model-profile-named` `[profile]` when neither pool file holds the id (any
  letter case; `*` is never a profile id); `Io`. Writes the record only: no render, no pool file
  touched. On D-Bus, the pipe and `ManagerClient` (`set_model_profile_tags`, `acting_for`).
- **Pool writes prune** the record as in (1); a failed prune write fails the call with `Io` after the
  pool write landed (the orphan is harmless and the next write retries).
- `GET /api/profiles/model`: each row gains `tags: [string]` from the record (one more `ReadFileAs`
  over the same connect; a missing record is `[]`; a failed read is the list's 502 as for the other
  files). `GET /api/profiles/model/{id}`: the document gains `tags: [string]` the same way.
- **`PUT /api/profiles/model/{id}/tags`** `{"tags": [string]}`: 204; 404 `no-model-profile-named`;
  422 `server-bad-tags` `field` `tags`; 400 `tags-malformed` (the route's body, as the instance route);
  401, 403 (ending the session), 503, 502 as every manager-backed route. No revision: the record is not
  the section, so a chip save leaves the page's section revision valid and a pending form edit is not
  refused as changed elsewhere. `tags` stays out of `WEB_MODEL_PROFILE_KEYS`.
- **Restart: none** (user, 2026-11-22). The record touches no `models.ini` and no render, so
  llama-server sees nothing and the reload caveat of the native key does not apply.

**(4) The GUI and macOS.** Under the manager (Linux, Windows) the GUI shows no tags in this step; its
saves rewrite only the section, so they never touch the record; its delete prunes through the
manager's pool write; its rename carries the tags as in (1). `pai` gets no tags command now. macOS has
no manager, no bff and no router, and keeps its files per user: it has no model profile tags in this
step (no record, nothing read). If a macOS GUI control comes later, a per-user `model-tags.ini` beside
`models.ini` with the same `pai-core` functions is the shape; not designed now.

**(5) Suggestions: one vocabulary** (user, 2026-11-22). The instance, server profile and model profile
tag fields all suggest the union of the three, from reads the fe already makes plus the Models list's
`tags`; no backend. The designer extends brief 15's rule.

**(6) The router and the client list** (built with item 14; recorded so it starts from here).
- llama-server's own `/v1/models` carries no framework tags (its `"tags"` field stays empty: no
  `tags` key is written). The gateway's `GET /v1/models` builds its own list: each model profile at
  least one instance serves (`pai_core::assign::rows`, effective) once, `{id, object: "model",
  created, owned_by, tags}`, `tags` from the record (`model_tags::tags_of`), the field name llama-server
  uses. A client talking to an instance's port directly sees no tags: documented. Tags are visible to
  every API client the gateway admits; documented with the route.
- **Routing by tag: `"model": "tag:<tag>"`** (user, 2026-11-22). A profile id never holds `:`
  (`checks::valid_model_profile_id`), so the prefix cannot shadow an id. Among several served profiles
  with the tag, item 14 sets the order (proposed: one already loaded on a running instance, then the
  first by id); none is the unknown-model answer.
- The director (step 14) reads and copies the record's sections with the profiles it holds and pushes
  (a profile copied without its section arrives untagged); its design takes this with it.

**Trust boundaries.** Unchanged in kind: tags are written only by a `pai` member through the manager
(`configure`; the bff as the signed-in user through the `As` method), judged by the manager, which
fails closed (a refused list writes nothing; an unknown id writes nothing). Readers are signed-in
administrators (the Models page), any manager client (the record is readable as `assignments.ini`
is), and later API clients through the gateway, who learn the tags and nothing else of the profile.

**(7) Slices (each test first; Linux, the Windows code type-checked).**
- **MT1. The record in `pai-core` and the manager.** `model_tags.rs`; `SetModelProfileTags` and its
  `As` on D-Bus, the pipe and `ManagerClient`; `model-tags.ini` in `read_only_file`; the prune after
  every pool write. Done when: `tags_of` matches any letter case and ignores orphans; `set` with `[]`
  removes the section and keeps every other byte; `prune` drops only ids in neither pool text; an e2e
  sets `["coding","fast"]` and reads `Tags = coding,fast` under `[<id>]`, through D-Bus and the pipe;
  nine tags or `Bad Tag` is `server-bad-tags` and the record is unchanged; an id in neither pool file,
  and `*`, is `no-model-profile-named`; a profile in `models.ini.disabled` is accepted; `SetModelProfileTagsAs`
  for a non-member is refused and for a non-bff caller too; a client `WriteFile("model-tags.ini")` is
  a bad name; a pool write that deletes a profile leaves the record without its section, a write that
  keeps it leaves the record byte for byte; neither `models.ini` nor any `models@<id>.ini` changes on a
  tags call.
- **MT2. The bff and the GUI's rename.** Rows and the page document carry `tags`; `PUT
  /api/profiles/model/{id}/tags`. Done when: `crates/bff/tests` show a row's `tags` from the stub's
  record, `[]` with no record; 204 on a save and the stub received the list; 404, 422 `field` `tags`,
  400 `tags-malformed`, 403 ending the session; the page's section revision is the same before and
  after a tags save. In `pai-app`, a rename through the manager backend leaves the new id with the old
  id's tags and the old section gone (a test against the backend seam). `fe/briefs/api-contract.md`
  gains the route and fields (docs agent).
- **MT3. The web UI** (designer's brief first): chips on the model profile page saved at once, labels
  and a tag filter on the Models page, the shared suggestions of (5). Done when: the brief's criteria
  pass and the UX check is green.
- Item 14 takes (6); step 14 takes the director's line of (6).

**(8) Decisions (user, 2026-11-22).** 1. A side record, not llama.cpp's `tags` key (the architect had
recommended the key). 2. A tags-only save asks no restart. 3. One shared vocabulary for instance,
server profile and model profile tags. 4. Routing by `"model": "tag:<tag>"`.

**(9) Amendment (2.99.2 re-evaluation, 2026-12-01).**
- **Keyed by the UR id**: `model-tags.ini` sections are the model profile's generated id, the same
  as UR2's "the tag record by id".
  - A rename writes the name only, so tags never move. MT2's rename-carrying test drops, and so
    does the GUI.
  - MT1 to MT3 are built **after UR2**, so the record is born keyed by id and needs no migration.
  - They need no part of UL0's deploy, since they add a new file.
- **The pool is `models.ini` alone**, since `models.ini.disabled` is gone. The prune reads
  `models.ini` only, and MT1's "a profile in `models.ini.disabled` is accepted" case drops.
- **The model list for the gateway**, (6), comes from the instance profiles' entries in
  `instance-profiles.ini` that the instances' records name. `assign::rows` and `assignments.ini`
  are retired.
  Amended by "The gateway" (2026-12-03): the list is read from the backends' `GET /v1/models`.

### About and node info (user, 2026-11-22, `PLAN.md` "About and node info"): accepted (user, 2026-11-22), the manager reads the node

The requirement: the web About page shows only the framework's version and the operating system, with
its version, of the machine the web service runs on (the node's bff today, the director's in step 14).
The host name and the engine and GPU runtime versions it shows today move to the node's info, which also
gains every engine's version, the node's OS and version, and the GPU driver versions: the kernel
driver's and the Vulkan driver's, per GPU.

**What exists (checked 2026-11-22).**
- `GET /api/version` answers `{"version"}`, `GET /api/node` answers `{"name", "api", "version",
  "engines"}` (`crates/bff/src/node.rs` `document`); both are session-gated, ask the manager nothing
  and leave the idle deadline alone (`Sessions::peek`, which still hands back the identity), and the
  shell polls them (`crates/bff/README.md` "The node"). `engines` already lists every engine that ships
  a versions file (`pai_core::versions::installed`), so Strata (13c) appears when its package writes
  `versions/strata`: no new field is needed for "every engine".
- A polled read that asks the manager already exists: `GET /api/instances/{id}/boot` peeks the session
  and asks under `MANAGER_TIMEOUT` (5 s), 503 `client-unavailable` on no answer
  (`crates/bff/src/control.rs` 146-162).
- The engine probe gives no driver version: `--list-devices` prints name, description and memory only
  (llama.cpp v1.0.0 `common/arg.cpp` 1149-1175), `ggml_backend_dev_props` has no driver field
  (`ggml/include/ggml-backend.h` 167-184), and Vulkan's `driverName` reaches only a debug log line
  (`ggml-vulkan.cpp` 5455). The manager's device probe (`ProbedGpus`, `service.rs` 500-635) runs
  `llama-server --list-devices` as the manager itself (root, LocalSystem), bounded by
  `GPU_PROBE_TIMEOUT` (30 s), through `pai_core::proc::run_hidden_probe_within`, and `Devices` is gated
  on `control` asked quietly, the `As` form for a current `pai` member (`service.rs` 1820-1832): so the
  engine's Vulkan ICDs are already loaded by a root child of the manager today.
- The OS is read today only by `pai-app` (`crates/app/src/bench/host.rs` 166). The host's RAM and CPU
  readers are `pai-core` `host.rs`, called by the manager (`devices`).
- `ash` 0.38.0 (MIT or Apache-2.0) is already in `Cargo.lock` through `wgpu-hal` (the GUI's Slint):
  with its `loaded` feature, `Entry::load` opens the platform's Vulkan loader at run time and returns
  `LoadingError` when there is none (docs.rs, ash 0.38 `Entry`), so nothing links against libvulkan.

**Facts and where the manager reads each.**

| Fact | Linux | Windows |
| --- | --- | --- |
| OS name, version | `/etc/os-release`, else `/usr/lib/os-release`, never both: `NAME`, `VERSION_ID` (os-release(5)) | `RtlGetVersion` (ntdll): `"Windows"`, `<major>.<minor>.<build>` (Microsoft Learn, RtlGetVersion: documented as the kernel routine, ntdll listed as an export; chosen over `GetVersionEx`, whose answer depends on the caller's manifest) |
| Kernel | `uname(2)` release | the same `<major>.<minor>.<build>` |
| Engines and runtimes | unchanged: the packages' versions files, read by the bff | unchanged |
| Kernel driver, one row per GPU | each `/sys/bus/pci/devices/*` whose `class` is `0x03xxxx` (VGA and 3D controllers, so a compute card, or NVIDIA without `nvidia-drm`, is listed): the bus id, `vendor`, the bound driver (the `driver` link's name) and `/sys/module/<driver>/version`, present only when the module sets `MODULE_VERSION` (kernel ABI `sysfs-module`): ROCm's DKMS amdgpu (`7.1.9.31600000` on this machine) and NVIDIA's `nvidia` (`kernel-open/nvidia/nv.c` 126) do, an in-tree amdgpu, i915 or xe does not, so `version` is `null` and the fe shows the kernel | each present device of the display class, through `CM_Get_DevNode_PropertyW`: `DEVPKEY_Device_DriverVersion` (the INF `DriverVer`, such as `32.0.15.6094`; Microsoft Learn, DEVPKEY_Device_DriverVersion), `DEVPKEY_Device_DriverProvider`, `DEVPKEY_NAME`, and the bus id from `DEVPKEY_Device_BusNumber` and `DEVPKEY_Device_Address` (domain taken as 0; unverified on hardware) |
| Vulkan driver, per GPU | a child process `pai-manager vulkan-probe` (below): per physical device not of type CPU, `vkGetPhysicalDeviceProperties2` with `VkPhysicalDeviceDriverProperties` (`driverName`, `driverInfo`, `driverID`; core in Vulkan 1.2, else `VK_KHR_driver_properties`) and `VkPhysicalDevicePCIBusInfoPropertiesEXT` (`VK_EXT_pci_bus_info`) for the bus id (docs.vulkan.org refpages of both) | the same child; the loader `vulkan-1.dll` comes with the GPU driver |

**Recorded at the AN1 review (2026-11-22).**
- **A row's `driver` and `version` are each OS's own driver identity, not one meaning.** Linux: the
  kernel module bound (`amdgpu`) and its `MODULE_VERSION`. Windows: `DEVPKEY_Device_DriverProvider`
  (the INF's provider, a company name such as `Advanced Micro Devices, Inc.`) and
  `DEVPKEY_Device_DriverVersion` (the INF `DriverVer`). Accepted: Windows exposes no kernel module
  name a user would recognise, the service name (`DEVPKEY_Device_Service`, `amdkmdag`) says less than
  the provider, and `DriverVer` is the version the vendor's installer and Device Manager show
  (Microsoft Learn, DEVPKEY_Device_DriverProvider, DEVPKEY_Device_DriverVersion). The fe labels the
  pair "driver" and "version", never "kernel module". `GpuDriver`'s field doc says "kernel driver
  bound", which is the Linux reading only (`crates/core/src/host.rs` the struct): a doc fix, no
  behaviour change.
- **The Windows bus id assumes domain 0** and splits `DEVPKEY_Device_Address` as device in the high
  word, function in the low word, the PCI bus driver's encoding (Microsoft Learn, DEVPKEY_Device_Address).
  Unverified on hardware: a host with a second PCI segment would show a wrong id and its Vulkan row
  would not join, which degrades to an unmatched row (the join's fallback), never a wrong driver on
  another GPU unless two segments carry the same bus, device and function. Check on the first Windows
  machine with a GPU (step 1's run).
- **The sysfs `driver` link** points at `../../../bus/pci/drivers/<name>`, not at `module/`
  (kernel ABI `sysfs-bus-pci`); the reader takes the link's last component only, so it is right. That
  driver name is taken as the module name for `/sys/module/<name>/version`, which holds for amdgpu
  and nvidia; a driver whose module is named otherwise gives `version: null`, a fact, never a wrong
  version. The doc comment and the test fixture in `host.rs` that write `module/<name>` are a doc fix.

**The Vulkan reader.**
- **Options.** (a) **A hidden subcommand `pai-manager vulkan-probe`, run as a child** with
  `run_hidden_probe_within` under an 8 s bound, printing one JSON document on stdout that the manager
  parses with caps (recommended). The child links `ash` (`loaded`): an ICD that hangs or crashes kills
  the child, not the manager, and the bound frees the caller. (b) **The same code in the manager's
  process**: no spawn, but every ICD (vendor code) is loaded into the long-lived root service, where a
  hang or a crash takes the manager down and its memory stays mapped. (c) **The engine's probe**:
  llama-server prints no driver field; a patch to `--list-devices` is ours to carry on every release.
  (d) **`vulkaninfo`**: not shipped by our packages (vulkan-tools). (a) has the same exposure as today:
  the device probe already loads the same ICDs as root; dropping the child to the `private-ai` user
  (which has `render` and `video`) is a possible later hardening, not needed for parity.
- **Fallbacks, each a fact, never an error:** no loader (`Entry::load` fails) or no ICD
  (`vkCreateInstance` answers `VK_ERROR_INCOMPATIBLE_DRIVER`) gives `"vulkan": "none"` in the reply
  and `vulkan: null` on every row; a child that times out, crashes or prints what does not parse gives
  `"vulkan": "failed"`; a device below 1.2 without `VK_KHR_driver_properties` gives a row's `vulkan` with
  `driver` and `info` `null`; a device without `VK_EXT_pci_bus_info` cannot be joined and becomes its own
  row (below). `driverVersion` is not sent: its encoding is the vendor's (`ggml-vulkan.cpp` 1874-1876
  decodes AMD's apart), while `driverInfo` already carries the readable version (Mesa's, NVIDIA's).
- **Join.** A Vulkan device whose bus id matches a kernel row fills that row's `vulkan` (and its `name`
  from `deviceName` when the row has none, as on Linux); an unmatched one is appended as a row with
  `driver` and `version` `null`. The rule lives in the manager (`pai-core`), so the director gets the
  same rows.
- **The child's document** (accepted at AN2's review, 2026-11-22; `pai_core::vulkan`): one JSON line on
  stdout, `{"vulkan": "ok"|"none"|"failed", "gpus": [{"pci", "name", "type", "driver", "info"}]}`;
  `pci` in sysfs' form (`0000:03:00.0`, lower-case hex), `type` Vulkan's device type, a key left out
  or a text over 256 bytes is `null`, a document over 4 MiB, not JSON, or with another status word
  is `failed`. A node whose only devices are of type `cpu` (llvmpipe) answers `none`: no GPU has a
  Vulkan driver, which is what the page needs to say. `VK_EXT_pci_bus_info` and
  `VK_KHR_driver_properties` are **device** extensions (Vulkan refpages, "Extension Type"), so the
  child asks `vkEnumerateDeviceExtensionProperties` per device (driver properties are also core from a
  device `apiVersion` of 1.2) before chaining either struct, and creates its instance with the
  `apiVersion` (1.1 or more) that lets it call the core `vkGetPhysicalDeviceProperties2`. The child
  runs as the manager's account (root, LocalSystem), inherits the manager's environment and loads
  only the platform's loader and the ICDs it names.
- **Cost and cache.** A child spawn plus loader and ICD start, well under the bound (a guess, not
  measured: the first slice's test run on this machine gives the figure for the README). The Vulkan
  answer (success, `none` or `failed`) is cached for 10 minutes, so a polled page spawns at most one
  child per 10 minutes and a userspace driver upgrade shows within that; concurrent callers share one
  run (the `ProbedGpus` serial-probe pattern). The OS, kernel and sysfs or CfgMgr32 reads are not
  cached: a few small reads per call.

**The manager method: `NodeInfo` / `NodeInfoAs`.** One read, on D-Bus, the pipe and `ManagerClient`,
gated exactly as `Devices` (`control` asked quietly; the `As` form only from the bff's account for a
current `pai` member), because it may spawn a child. Answer:
`{"os": {"name", "version", "kernel"}, "vulkan": "ok"|"none"|"failed", "gpus": [{"pci", "vendor",
"name", "driver", "version", "vulkan": null | {"driver", "info"}}]}`, every text field a string or
`null`; `vendor` the PCI vendor id as 4 lower-case hex digits (`1002`, `10de`, `8086`; the fe's strings
name them); rows in bus id order, kernel rows first. Bounds: os-release read up to 4 KiB, each sysfs
value up to 128 bytes and printable ASCII trimmed (the versions files' rule), each Vulkan string up to
256 bytes, at most 32 rows, the child's stdout capped by `PROBE_STREAM_CAP`; a value outside these is
`null`. A plain method rather than a field of `Devices`: the device list is the engine's view and its
cold probe can take 30 s, the node info is the host's and polled. Additive, so it follows the
playbook's protocol rule (local skew needs a broken install). Step 14: the director calls the node
manager's `NodeInfo` over the mutual TLS channel, under Part 2's "Who may act on which node", and
answers `GET /api/nodes/{node}` with the same object.

**The bff's routes.**
- `GET /api/version`, the About read (decision 3): `{"version", "name", "os": {"name", "version", "kernel"}}`.
  `name` is the host name of the bff's machine (`listen::hostname()`, the value `/api/node` already
  answers; added 2026-11-22 from brief 18 section 9): the shell reads the navigation's host name here, so
  it never waits on `/api/node`'s manager call (up to 10 s cold). About still shows only the version
  and the OS. Exposure unchanged: the same session-gated value `/api/node` gives, and the `Host` guard
  already accepts it. In step 14 this is the director's machine; a node's name comes from
  `/api/nodes`.
  The bff reads `os` itself with the same `pai-core` reader (it is the web service's machine, and the
  readers need no privilege: the bff's unit hides `/dev` and `/usr/lib/modules`, not `/etc` or `/sys`,
  systemd.exec(5)). It keeps its rules: no manager, idle deadline unmoved, 401 or 200. In step 14 the
  director's bff answers its own machine here, beside `nodes`.
- `GET /api/node`, the node's info: today's `{"name", "api", "version", "engines"}` from the bff, plus
  `os`, `vulkan` and `gpus` from `NodeInfoAs` as the signed-in user. Its rules, restated:
  - **Idle deadline: still left alone.** It is a polled read; the session is read with `peek`, whose
    identity is the `As` principal (as `boot_read` peeks).
  - **Manager down or slow: a partial 200, not 503** (preference: the navigation's host name and the
    versions must not vanish with the manager). `os`, `vulkan` and `gpus` are `null` (unknown, distinct
    from `gpus: []`, a node with no GPU), plus `"nodeInfo": {"key": "client-unavailable", "args": []}`
    so the page can say why; any other client failure is `"nodeInfo": {"key": "client-other", ...}`.
    Without a failure, `nodeInfo` is absent.
  - **A refusal of the user ends the session**, 403 `session-not-administrator`, as every `As` read.
  - **Bound:** the bff waits `NODE_INFO_TIMEOUT` = 10 s (the child's 8 s plus the reads); the fe's 15 s
    for a `GET` stays above it. No manager ask without a session: 401 `session-required` first.
- No new route. The About page reads `/api/version` only; the host name, engines and runtimes, OS and
  GPU drivers go to the node's info page or section (the designer's brief decides where).

**Trust boundaries.** The bff to the manager is the existing `As` boundary (the manager trusts the
bff's account for a principal and checks `pai` itself); the manager to its child is a process it
spawns from its own executable, reading only stdout, capped and parsed as untrusted text. What a
signed-in administrator learns is more fingerprinting detail (kernel, driver versions), behind the
same session; nothing reaches a visitor. A caller without `control` cannot make the manager spawn the
child (refused before the read, as `Devices`). Fails closed: an unreadable or malformed value is
`null`, never a guess, and no failure of the reader fails `/api/node` as a whole.

**Slices (each test first; Linux, the Windows code type-checked).**
- **AN1. The host readers in `pai-core`.** `host::os(root)` and `host::gpu_drivers(root)` over a
  fixture root; the Windows readers behind a seam. Done when: an `/etc/os-release` fixture gives
  `Ubuntu`/`26.04`; with only `/usr/lib/os-release` that one is read, with both only `/etc`'s; a missing
  or 5 KiB file is all `null`; a PCI tree with a `0x030000` amdgpu device and `module/amdgpu/version`
  gives one row with its version, a `0x030200` nvidia device a row, a `0x020000` NIC no row, a driver
  with no `version` file a row with `version: null`, an unbound device a row with `driver: null`; 40
  display devices give 32 rows; the Windows code type-checks.
- **AN2. The Vulkan probe and its join.** `pai-manager vulkan-probe` and its parser and join in
  `pai-core`. Done when: the parser turns a fixture document into rows and refuses (as `failed`) a
  document over the cap, a non-JSON one and strings over 256 bytes (cut to `null`); the join fills a
  kernel row with a matching bus id, appends an unmatched device as its own row, and skips a CPU-type
  device; a probe script that sleeps past the bound gives `failed` within bound plus 1 s; a script that
  prints `none` gives `none`; two concurrent calls run the script once and a call within 10 minutes
  runs it not at all (a clock seam). Run once by hand on this machine (the user's go-ahead, a GPU
  read) to record the real rows and the time in the README.
- **AN3. `NodeInfo` / `NodeInfoAs` in the manager.** Done when: an e2e over D-Bus and the pipe returns
  the document from fakes; a caller without quiet `control` is refused and the probe never ran; `As`
  for a non-member, and `As` from a caller that is not the bff, are refused; `ManagerClient::node_info`
  decodes it.
- **AN4. The bff's replies.** Done when: `crates/bff/tests` show `/api/version` with `os` from a
  fixture root and `name` equal to `/api/node`'s `name`, the fake manager never connected; `/api/node` with the unchanged fields plus `os`,
  `vulkan`, `gpus` from the fake manager, asked `NodeInfoAs` with the session's user; the idle
  deadline unchanged after either read; a fake manager that does not answer within the bound gives
  200 with the bff's fields, `os`/`vulkan`/`gpus` `null` and `nodeInfo` `client-unavailable`; a refusal
  gives 403 `session-not-administrator` and the session ended; 401 with no session and the manager
  never connected. `fe/briefs/api-contract.md` and `crates/bff/README.md` gain the fields (docs agent).
- **AN5. The web UI** (designer's brief first): About shows version and OS only; the node's info shows
  name, OS, engines and runtimes, and per GPU the kernel and Vulkan drivers. Done when: the brief's
  criteria pass and the UX check is green.
- Step 14 takes the director's call of `NodeInfo` and `GET /api/nodes/{node}`.

**Decisions (user, 2026-11-22).** 1. The manager reads the node facts, through `NodeInfo` /
`NodeInfoAs` added now (the architect had recommended the bff). 2. The Vulkan driver per GPU is included,
read by the manager (the architect had recommended leaving it out). 3. About reads `/api/version`
with `os` added. The architect's calls within them: a plain method gated as `Devices`, a child
process for the Vulkan read, a partial 200 for `/api/node` when the manager is down, a 10-minute cache
of the Vulkan answer.

### Create, clone and delete model profiles from the web (user, 2026-11-22, `PLAN.md` "Create and delete model profiles from the web"): accepted (user, 2026-11-22), the recommendations

The requirement: the web deletes a model profile only when it is switched off (its section in
`models.ini.disabled`) and assigned to no instance, otherwise the manager refuses with a keyed refusal
naming the reason (and the instances); the web creates a model profile from an id and its model file
or Hugging Face repo, born switched off; creating can also clone an existing profile, copying its
settings (user, 2026-11-22, same day); deleting drops its tags ("Tags on model profiles"). Built with
slice 17 (fe brief 16).

**What exists (checked 2026-11-22).**
- No manager method creates, renames or deletes a model profile. The GUI writes the pool files whole
  through `WriteFile` (`crates/app/src/model_profiles.rs` `delete` 1586, `rename_with` 1641, `save`
  1393); its delete removes the section from both files, switched on or not, assigned or not, and
  leaves any key naming it in `assignments.ini` (an orphan key: renders nothing while the pool lacks
  the id; `assign.rs` `render`).
- Every pool write goes through `check_and_write` (`service.rs` ~1062): `check_contents` (for
  `models.ini.disabled`: `checks::models_disabled_file`, `model_profile_ids_free`, the renders, the
  model files and memory of what renders), `write_served_file`, `render_all_locked`. The section rule
  (`checks::model_profile_section`, ~907) requires the id rule (`model_profile_id`: not empty, `a-zA-Z0-9.-_`,
  so `*` fails) and a model source (`model_profile_has_model`): a non-blank `model` or a non-blank key of
  `checks::FETCH_KEYS` (`hf-repo`, `model-url`, `docker-repo`), else `model-profile-no-model`; MP1 moved
  `FETCH_KEYS` into `pai-core` and loosened the rule. The configurator's save uses the same rule
  (`checks::model_profile_source`, since M3b), and the web save adds M3b's exactly-one-source rule. Ids are one profile in any letter case across both files
  (`model-profile-name-taken`).
- Assignment keys are exact case (`assign.rs` `assigned`); `assign::rows` gives per instance and per
  pool id the explicit `value` and `effective` (the render's one rule).
- `DeleteServerProfile` (slice 14, `service.rs` 1458) is the precedent: configure, the `writing`
  lock, `read_record` of `instances.ini` (unreadable is `Io`, never "unused"), a refusal naming the
  holder, one action record. The bff's model profile routes use `model-profiles-malformed` for a body
  they cannot read and refuse control characters in values (`crates/bff/src/model_profiles.rs` 1230);
  the manager does not, because no manager method so far built a line from a value.

**(1) One create method with an optional source, or a separate Clone.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. `CreateModelProfile(profile, from, values)`**: `from` a source id or `""`, `values` the file pick | One method, one route, one refusal set | Two shapes in one call: the shape rule must be exact | **Recommended** |
| B. `CreateModelProfile(profile, values)` and `CloneModelProfile(profile, from)` | Two methods, two `As`, two routes or one route dispatching | None beyond A's; more wire to test | Rejected: the checks, lock and writes are the same |
| C. No manager method: the bff writes the pool with `WriteFileIf` as the switch does | No manager code | The delete rule (switched off, unassigned) would be the bff's, judged on a stale read and bypassed by any `pai` member's own `WriteFile`; the create's "born off, never overwrites" too | Rejected: the rule belongs where the lock is (playbook: a compare belongs under `writing`) |

**(2) The manager methods** (each with its `As` form for the bff: answered only to the bff's account
for a current member of `pai`; `configure`; the `writing` lock; one action record,
`create_model_profile` / `delete_model_profile`, target the profile; a refusal writes nothing unless
said otherwise). No `engine` argument: model profile methods have none (`SetModelProfile`), one engine
per node today.

**`CreateModelProfile(profile, from, values)`**, D-Bus `(ssa(ss))`, `As` `(sssa(ss))` (principal first).
`values` is the file pick, the keys llama.cpp reads: `model`, or `hf-repo` with an optional `hf-file`
(the `value` object `GET /api/hf/files` already answers). Checks, in order:
1. Before the lock, no file read: the **shape**. Exactly one of `from` (non-empty) and `values`
   (non-empty); `values` keys only `model`, `hf-repo`, `hf-file`, each once; `model` xor `hf-repo`;
   `hf-file` only with `hf-repo`. Otherwise `Invalid(model-profile-bad-source [profile])` (new key).
   Then each value: not empty after trimming spaces and tabs, **no control character** (a newline
   would add lines, so a section, to the file the manager builds), no Unicode space at an end, else
   `Invalid(model-profile-bad-text [key])` (new key); a `;` or `#` is `comment-markers [key]` (the
   existing rule; `hf-repo` and `hf-file` join `MODEL_PROFILE_TEXT_KEYS`). This is the manager failing
   closed: the bff checks the same, but a `pai` member may call D-Bus directly.
2. Under the lock: the **id**, `model_profile_id` (`invalid-model-profile-id [profile]`; `*` and the
   empty id fall here). Both pool files read (absent is empty, any other failure `Io`).
3. **Taken**: either file holds the id in any letter case: `model-profile-name-taken [profile]`
   (existing key). A create never overwrites.
4. **The source** (clone only): `from` must be a pool id, looked up as the render does (`models.ini`
   first, then `models.ini.disabled`, any letter case); absent, or `*`, is `no-model-profile-named
   [from]` (existing key). `[*]` is the pool's global section and is never cloned.
5. **The section** built: a new one is `[<profile>]` and one `key = value` line per value, sorted by
   key (`hf-file`, `hf-repo`, `model`), in the ending style of `models.ini.disabled` (`detect_eol`;
   `\r\n` when the file is absent or empty, as the GUI writes). A clone is the source section's bytes
   as `ini::text::section_text` gives them (comments, key order, every key, `load-on-startup`
   included) with its header line replaced by `[<profile>]`, given the file's ending when its last line
   has none. Appended to `models.ini.disabled` (a newline first when the text does not end with one;
   a missing file is created holding the section alone). **Born switched off** whatever the source's
   state.
6. **Born unassigned**: before the pool write, every key naming the id in any letter case is removed
   from every section of `assignments.ini` (written only if it changed). These keys are orphans (the
   pool does not hold the id yet), so removing them changes no render; they exist only after a GUI
   delete of an assigned profile or a hand edit, and without this step a hand `on` key would serve
   the new profile at once although it is switched off. A create refused at step 7 keeps this
   cleanup (dead keys only).
7. **The pool write**: `check_and_write(ModelsDisabled, new text)`, every existing check included (the
   section rule, ids free, the renders). A `model` file is not checked for existence here: a switched-
   off, unassigned profile renders nowhere, and the existing checks judge the file when a switch-on
   or an assignment makes it render.
8. **Tags** (once "Tags on model profiles" MT1 is built): the record is set for the new id with
   `model_tags::set`, the source's tags for a clone (question 2), `[]` for a new profile (which also
   drops a hand-left orphan section). A failure here is `Io` after the profile landed (a label; the
   page shows the error), as MT1's prune.

What a clone **never** copies: assignments (step 6 makes sure of it), the switch state (step 5), the
revision (the new section has its own). What it copies: every line of the section, and the tags
(question 2). An edge accepted: a source section holding a hand-written `;` or `#` in a free-text
value (allowed in place by decision c1, which exempts only lines a section of the same id holds) is
refused at clone as `comment-markers [key]`; the administrator edits the source first.

**`DeleteModelProfile(profile)`**, D-Bus `(s)`, `As` `(ss)`. Checks, under the lock, in order:
1. The id rule fails, or the id is `*`: `no-model-profile-named [profile]` (no path is built from it
   anyway; the pool files are fixed names).
2. Both pool files read (absent empty, other failure `Io`). `models.ini` holds the id in any letter
   case: **`model-profile-enabled [profile]`** (new key; switch it off first). A twin left in both files
   by an interrupted switch is this refusal too (switching off clears the twin). Neither file holds
   it: `no-model-profile-named [profile]`.
3. `instances.ini` with `read_record` (unreadable `Io`, never "unused") and `assignments.ini` (absent
   empty, other failure `Io`). For each instance of the record, in record order, the instance
   **assigns** the profile when its section holds a key naming the id in any letter case with
   `inherit`, `on` or `off`, or when `assign::rows` gives the id `effective` (a hand `* = on` serves a
   switched-off profile; `* = inherit` does not, so it does not block). Any such instance:
   **`model-profile-assigned [profile, "<a>, <b>"]`** (new key; the instance ids joined with `, `,
   which no instance id contains). An explicit `off` counts: it is a row the admin set, and deleting
   under it would leave a key that a later profile of the same id inherits.
4. The new `models.ini.disabled` is the text with every section of that id removed (any letter case,
   repeated `delete_section`), written with `check_and_write(ModelsDisabled, …)` (renders included,
   none changes). Tags: MT1's prune after every pool write drops the section in the same call (built
   with MT1; before it there is no record).

**Errors and keys.** All refusals are keyed `checks::Refusal` (`ManagerError::Invalid`): no new
`ManagerError` variant, so D-Bus, the pipe and `ClientError` carry them unchanged (playbook). New keys
in `checks::KEYS`, `Refusal::text` and both strings files: `model-profile-bad-source [id]`,
`model-profile-bad-text [key]`, `model-profile-enabled [id]`, `model-profile-assigned [id, instances]`.
Reused: `invalid-model-profile-id`, `model-profile-name-taken`, `no-model-profile-named`,
`comment-markers`, `model-profile-no-model`.

**The `model` rule loosened** (needed for an `hf-repo` create, question 1): `model_profile_section`
requires a non-blank `model` **or** one non-blank `FETCH_KEYS` key (`hf-repo`, `model-url`,
`docker-repo`); `FETCH_KEYS` moves to `pai-core` `checks.rs`, the manager's model file and memory
checks read it there. It applies to every pool write (the GUI's too); the GUI's own pre-check
(`model_profiles.rs` 1452) stays strict, and the GUI's `ModelProfile` has no `hf-repo` field, so a GUI
save of an `hf-repo` profile is refused `model-profile-no-model` before anything is written, never a
silent drop of the key (fail closed; a GUI field waits for a request).

**Wire.** Pipe: `{"method": "CreateModelProfile", "profile", "from", "values": {<key>: <string>}}`
(`from` a string, `""` for none; `values` an object of strings, `{}` for none; any other type or a
missing field `BadRequest`), `{"method": "DeleteModelProfile", "profile"}`, their `As` with
`principal`. The manager sorts `values` by key before building anything (playbook: JSON object order
differs per build). `ManagerClient`: `create_model_profile(profile, source: &ModelProfileSource)`, the
enum `From(id)` / `Model(path)` / `Hf { repo, file: Option }`, and `delete_model_profile(profile)`,
default body `Other` as their siblings, the `As` name when `acting_for` set a principal. The protocol was not raised
(additive methods, as slice 14: the bff and the manager ship together).

**Atomicity and the lock.** Each call is one critical section under `writing`: every check, the
assignment cleanup, the pool write, the renders and the tags write see the same files, and no other
manager write interleaves. Crash points: create killed after step 6 leaves dead keys removed (no
render changes); after step 7 and before step 8 a profile with no tags; delete is one file write
(atomic replace) plus MT1's prune (an orphan section is harmless and the next pool write prunes it).

**Revisions: none** on either route. A create never overwrites (step 3). A delete is judged on the
state under the lock (switched off, unassigned), which is what makes it safe; a section revision
would only refuse a delete because someone edited a profile that is about to go, as
`DeleteServerProfile` takes none. A retried create answers 409, a retried delete 404, so a timeout's
ambiguity is visible (slice 14's rule).

**(3) The bff routes** (mirroring the server profile pool; each 401 `session-required` with no
session and nothing asked, `sessions.current`, 403 `session-not-administrator` ending the session,
503 `client-unavailable` (no manager, or the limit ran out before the call was handed over), 504
`client-timeout` once the call was handed over and its outcome is unknown (the server save's rule,
`crates/bff/README.md`; corrected 2026-11-23, slice W1), anything else 502 `client-other`; the write
timeout of `POST /api/profiles/server`):
- **`POST /api/profiles/model`** `{"id": string, "from": string}` or `{"id": string, "values":
  {"model": string} | {"hf-repo": string, "hf-file"?: string}}`: 201 `{id}`. 400
  `model-profiles-malformed` for a body it cannot read (not an object, a non-string, an unknown
  field, both or neither of `from` and `values`, a `values` key outside the three, a control
  character, the existing route family's key); 422 `invalid-model-profile-id` `field` `id`; 422
  `comment-markers` `field` the key; 422 `no-model-profile-named` `field` `from`; 422
  `model-profile-no-model` / `model-profile-bad-source` (`field` `values`) if one ever reaches the
  manager; 409 `model-profile-name-taken` `[id]`. Values trimmed of spaces and tabs as the save does.
- **`DELETE /api/profiles/model/{id}`**: 204; 404 `no-model-profile-named` `[id]`; 409
  `model-profile-enabled` `[id]`; 409 `model-profile-assigned` `[id, instances]`.
- The list (`GET /api/profiles/model`) needs nothing new: the new profile is a row with `enabled:
  false` and no assignments. Whether a row offers Delete is the fe's reading of `enabled` and the
  row's assignments; the manager's refusal stands for a stale page.

**(4) The GUI and `pai`: unchanged in this step** (`PLAN.md`: "the GUI keeps writing the pool files
whole"). Moving the GUI's delete to `DeleteModelProfile` would put the web's rule on the desktop (a
profile switched on, or assigned, could no longer be deleted in one click), and macOS has no manager,
so `model_profiles.rs` keeps both paths anyway. The asymmetry is accepted and documented: the GUI's
delete can remove a switched-on or assigned profile and leaves orphan assignment keys, which the web's
create cleans (step 6). If the user wants one rule everywhere later, the GUI's Linux and Windows
backend calls the two methods and macOS keeps the file path: a small slice, not designed now.

**Trust boundaries.** Unchanged in kind. Browser to bff: the session and `pai` membership as every
write route. bff to manager: the `As` rule (only the bff's account, only for a current `pai` member,
re-checked per call). Local client to manager: `configure` (polkit, the member's own password on
Linux; `pai` on Windows). The manager builds file lines from caller text for the first time, so it
judges every byte itself (shape, control characters, comment markers, the id charset) before the
lock and refuses before writing; ids never build a path (the pool files are fixed names). An attacker
with a session can create switched-off profiles (nothing runs until an assignment or switch, both
already `configure`) and delete unused ones (exactly what the rule allows); without a session, nothing.

**(5) Slices (each test first; Linux, the Windows code type-checked).**
- **MP1. The manager.** The loosened `model` rule and `FETCH_KEYS` in `pai-core`; `CreateModelProfile`,
  `DeleteModelProfile` and their `As` on D-Bus, the pipe and `ManagerClient`; the four keys. Done when:
  a create with `model` writes `[x]` / `model = /m/x.gguf` at the end of `models.ini.disabled`, every
  other byte kept, and nothing in `models.ini`; with `hf-repo` only it is accepted; a clone of a
  switched-on source lands in the disabled file with the source's lines byte for byte under the new
  header, its trailing blank lines left out (the separator before the next section is layout, not the
  source's lines: a mid-file and a last source clone alike, and the call's keys follow the last line
  with no blank between); an `assignments.ini` holding `X = on` for the new id `x` under an instance loses that key and
  the render of that instance stays `[*]`-only; a taken id (other case, either file) is
  `model-profile-name-taken`, `*` and `a b` are `invalid-model-profile-id`, `from` absent or `*` is
  `no-model-profile-named`, both or neither source and `hf-file` alone are `model-profile-bad-source`,
  a value with `\n` is `model-profile-bad-text` and no file changed; delete of a switched-on profile
  is `model-profile-enabled`, of one with an explicit key under two instances is `model-profile-assigned`
  naming both, of one served only through a hand `* = on` is refused too, under `* = inherit` it
  is removed; an unreadable `instances.ini` is `Io` and nothing removed; the `As` forms refuse a
  non-member and a non-bff caller; through D-Bus and the pipe each; each crate's clippy and fmt green.
- **MP2. The bff.** The two routes. Done when: `crates/bff/tests` show 201 `{id}` and the stub received
  the call with `from` or sorted `values`; each 400 case above; 422 `field` per key; 409 and 404 relayed
  with their args; 403 ending the session; 401 asking nothing. `fe/briefs/api-contract.md` gains both
  routes (docs agent).
- **MP3. The web UI** (slice 17, the designer's brief 16 first): a create form (id, the model or
  Hugging Face pick from M2/M3, or "clone from"), Delete offered on a switched-off, unassigned row,
  the refusals shown in their strings. Done when: the brief's criteria and the UX check.
- **W1. One timeout answer for every bff write** (added 2026-11-23). Today the revision-checked saves
  answer 504 `client-timeout` once the write was asked (`TimedOut`, `crates/bff/src/server.rs`), while
  the single-call writes answer a plain `tokio::time::timeout` with 503 `client-unavailable`, telling
  the page nothing changed when the write may have landed: `model_profiles::create` and `remove`,
  `server_profiles::create` and `remove`, `instances::create` and `remove`, `control::act`,
  `boot_write` and `tags_write`. W1 gives them the save's rule: 503 when no manager answers the
  connect or the limit runs out before the call is handed over, 504 `client-timeout` after it.
  Reads keep 503. Done when: per route, a fake manager that blocks past `write_timeout` after
  receiving the call gives 504 `client-timeout` and the session lives on; a fake connect that never
  returns gives 503; the existing tests stay green. The docs agent then fixes `crates/bff/README.md`:
  the 504 row on those routes, and the three places that say the 413 comes "before the session is
  read" (every write handler reads the session first and turns the body cap's rejection into 413
  after it, so no session is 401 whatever the body: the gate's rule, which stays).
- **W2. Every write under the write limit, and a lost manager after the hand-over is 504** (added
  2026-11-23, from W1's review). (a) `control::routes` gets the read limit (`MANAGER_TIMEOUT`, 5 s:
  `crates/bff/src/lib.rs` ~435), so the run verbs, `boot_write` and `tags_write` run under it; that is
  history (the routes predate `WRITE_TIMEOUT`), not a choice, and a boot switch (enable or disable plus
  a daemon reload, and from P1 a hop through the helper) or a tags write under the manager's write lock
  is a write like the others. `routes` takes both limits: `boot_read` keeps `MANAGER_TIMEOUT`, `act`,
  `boot_write` and `tags_write` take `write_timeout`. (b) A manager `Unavailable` (a broken stream, a
  missing reply) that comes back AFTER the call was handed over leaves the outcome unknown, so it is
  504 `client-timeout`, as the saves answer through `state.sent()`; before the hand-over (the connect
  failed) it stays 503. Applies to `write_failure`, `create_failure`, `action_failure` and the other
  failure mappers of W1's nine routes. Done when: per route, a fake manager that answers `Unavailable`
  after receiving the call gives 504 and the session lives on, and a connect that fails gives 503; a
  verb, a boot write and a tags write whose fake manager takes longer than the read limit but less
  than `write_timeout` answer their success, while the boot read still answers 503 past the read limit;
  the existing tests stay green. The docs agent then updates `crates/bff/README.md` (the "same 5 s
  timeout as the read" of the tags and boot writes, the verbs' rows, the 504 rows).
- **With MT1** (tags, after slice 17): MT1's done-when gains "a delete through `DeleteModelProfile`
  leaves the record without its section" and "a clone carries the source's tags; a create of a new id
  leaves no section for it".

**(6) Decisions for the user (recommendation first).**
1. **Create from `hf-repo` now**: (a) yes, with the `model` rule loosened as above (recommended: the
   accepted M4 picker writes `hf-repo` anyway and llama.cpp downloads it; the GUI refuses such a
   profile at its save rather than dropping the key); (b) `model` only now, `hf-repo` with M4.
2. **A clone copies the tags**: (a) yes (recommended: tags label the settings being copied, and a
   clone is born switched off and unassigned, so `tag:` routing cannot reach it until an admin acts);
   (b) no, a clone starts untagged.

**Decided (user, 2026-11-22):** 1 (a), create from `hf-repo` now with the `model` rule loosened; 2 (a),
a clone copies the source's tags.

### Instance labels (user, 2026-11-23): accepted (user, 2026-11-23), a label beside a fixed id

The user's words (2026-11-23, translated): "at some point let me rename the instance too (if it still
makes sense, since for me the instance is engine + port)". **Kept**: the id, which names the unit
(`llama.cpp@<id>`), the Windows service and its virtual account, the sections of `instances.ini` and
`assignments.ini`, the state folder and the log; it never changes after create. **Added**: one
framework key, `Label`, in the instance's `instances.ini` section, written only by the manager.
**Removed**: nothing. Rejected: a real rename of the id (a new Windows account SID, state and log
moved, journal history left under the old unit, a halfway rename to recover) and a name derived
only from engine and port (it changes with the server profile, and two stopped instances can share a
port).

- **What the web UI shows**: the label when set; otherwise `<engine> :<port>` (`llama.cpp :9931`) from
  the fields `ListInstances` already answers (`engine`, `port` of the instance's server profile), the id
  shown as the secondary, stable name. The wording and layout are the designer's (brief 16, 17f).
- **The text rule** (`pai-core` `checks::instance_label`): spaces and tabs trimmed at both ends; then
  empty, or 1 to 64 characters with no control character and no `;` or `#` (`checks::comment_markers`:
  the INI reader would cut the value). Refusal `instance-bad-label` `[label]`, or `comment-markers`
  `[label]`.
- **Empty clears it**: `SetInstanceLabel(id, "")` (after the trim) removes the `Label` line from the
  section, so the reader sees no label and the UI falls back to engine and port; never an empty key.
- **Unique on the node** (preference: two rows with one name defeat the point of a name): a label
  equal to another instance's label, ignoring letter case, is refused `instance-label-taken`
  `[label, other-id]`, judged under the manager's write lock. It is not compared with the fallback
  text nor with ids.
- **Who**: `configure`, as `SetInstanceTags`; works while the instance runs (nothing the engine reads
  changes, no render, no restart). The `As` form for the bff, answered only to the bff's account for a
  current `pai` member. One action-log record per call. Trust boundaries unchanged.
- **Protocol**: `SetInstanceLabel(instance, label)` `(ss)` and `SetInstanceLabelAs` (principal first, as
  every `As`), `NoInstance` for an id the record lacks; `ListInstances` rows gain `label` (empty string
  when unset on D-Bus, `null` on the pipe). The D-Bus row signature grows by one field: local skew needs
  a broken install (the packages pin `-core`), and the director's link will negotiate `Version`.

**Slices** (test first; Linux, the Windows code type-checked):
- **IL1. The manager and `pai-core`.** `checks::instance_label`, `InstanceInfo.label`, the reader of
  `Label`, `SetInstanceLabel` and `SetInstanceLabelAs` on D-Bus, the pipe and `ManagerClient`. Done
  when: `"  Coding box "` writes `Label = Coding box` under `[<id>]`, every other byte of
  `instances.ini` kept, and `ListInstances` answers it with `engine` and `port`; `""` and `"   "` remove
  the line and the row's label is empty/`null`; 65 characters, a control character are
  `instance-bad-label`, `a;b` is `comment-markers`, `CODING BOX` on another instance is
  `instance-label-taken` `[CODING BOX, <other>]`, an unknown id is `NoInstance`, each with no file
  changed; a running instance is relabelled without a stop; the `As` forms refuse a non-member and a
  non-bff caller; through D-Bus and the pipe each; each crate's clippy and fmt green.
- **IL2. The bff.** `PUT /api/instances/{id}/label` `{"label": string}`: 204; 400 `instance-malformed`
  for a body that is not that object; 422 `instance-bad-label` / `comment-markers` with `field`
  `label`; 409 `instance-label-taken` with its args; 404 `client-no-instance`; 403 ending the session;
  401 asking nothing; the write limit and W1/W2's rule (503 before the hand-over, 504 `client-timeout`
  after it, a lost manager after the hand-over included). `GET /api/instances` rows gain `label`
  (string or `null`). Done when: `crates/bff/tests` pin each answer above against the fake manager,
  the stub received the trimmed label, and the list carries `label`; the docs agent adds the route to
  `fe/briefs/api-contract.md` and `crates/bff/README.md`.

#### Amendment: generated ids, instances named by label or engine:port (user, 2026-11-27): accepted (user, 2026-11-27)

**The requirement** (user, 2026-11-27):
1. The user never types or sees an instance id. The manager generates it at create.
2. It stays fixed when the port changes, as the stable key of the unit (`llama.cpp@<id>`), the Windows
   service and its virtual account, the state folder, the log and the `instances.ini` section.
3. Every user-facing reference names the instance by its label, else `<engine> :<port>`.
4. engine:port is unique on the node at every moment.
5. (corrected by the user the same day, replacing "existing ids stay") Existing instances lose
   their ids at the 2.99.1 migration: every instance gets a generated id, on this machine `default`
   (label "embedding") and `inkling` (label "llm").

**Decisions.**
- **The id** (user, 2026-11-27, replacing a 32-hex UUID): **8 random lowercase hex digits**, from 4
  bytes of the OS's random source (`getrandom`). For example `3f9a2c1e`, giving `llama.cpp@3f9a2c1e`.
  It fits `paths::valid_instance_id` (1 to 32 of `a-z0-9-`, starting with a letter or digit)
  unchanged, so every path, unit, service and section rule holds.
  - The Windows virtual account `NT SERVICE\llama.cpp_<id>` becomes 18 characters, the service name
    within it. It is type-checked only until GR4's Windows CI run.
  - **Collisions** (user, 2026-11-27): 2^32 values make a clash rare but possible. So the manager
    draws the id **under its `writing` lock**, checks it against every id of the same kind on the
    node, and draws again on a clash. Two concurrent creates therefore cannot draw the same id.
- **Uniqueness**: on one node, **the port is unique per engine** whatever the host. That is stricter
  than today's binding rule, which lets `127.0.0.1:8581` and `192.168.1.5:8581` coexist; the
  stricter rule is what makes `<engine> :<port>` a name.
  - `CreateInstance` and `SetInstanceAddress` refuse a port another instance of the engine holds,
    with the existing `AddressInUse`, its argument the holder's display name.
  - A label must not have the form `<engine> :<digits>`, so a label never reads as another
    instance's fallback: `instance-bad-label`. Labels stay unique ignoring case.
- **The display name** is one `pai-core` function, `instance_display(record, id)`: the label, else
  `<engine> :<port>` (`llama.cpp :8581`). The manager puts display names, never ids, into every
  refusal argument that names an instance (`instance-profile-in-use`, `model-profile-in-use`'s
  holders, `AddressInUse`, `instance-running`), so `pai` and the bff show them as they come.
- **The API keeps the id as an opaque handle in URLs** (`/api/instances/{id}/...`, `#/instances/<id>`).
  Addressing by engine:port would let a port change between a list and an action reach another
  instance. The id is in every row for the links and is never shown.
- **`CreateInstance(engine, instanceProfile, label, hostname, port)`**. There is no id argument;
  `port` may be empty, and then the manager proposes the lowest free one from 8581. It answers the
  new id and the port. This supersedes IP3's `CreateInstance(id, p)`.
- **`ListInstances`** rows: `{id, engine, label, hostname, port, display, instanceProfile, state,
  converged, reason, pendingRestart}`.
- **`pai`** takes an instance as `<label>`, `:<port>` or `<engine>:<port>` (`--instance`), resolved
  through `ListInstances`; with none given it keeps today's target, `default`. Its output names the
  display name.
- **`default`'s protection** (`instance-protected`, `service.rs` 2884) goes: it guarded the fixed id
  the packages ship, and no fixed id survives the manager's start. `pai` with no `--instance` targets
  the node's only instance, and asks for `--instance` when there are several.
- **The instance profile migration is not affected.** Instance profile ids are names the user
  chooses and sees, not instance ids. The migrated profile keeps the name `default` because it came
  from the instance `default`.

**The re-key at the migration** (user, 2026-11-27). Every instance whose id is not a generated
one (not 8 hex digits) is re-keyed by the manager at its start, after IP2's migration and before
the renders. The step is idempotent, and it runs on a fresh install too: llama.cpp's package keeps
shipping `[default]`, which the first start re-keys. Per instance, from the old id `o` to the new id
`n`:
1. **Backup**, once for the whole step: `instances.ini.pre-uuid` beside IP2's `.2.99.0` set.
2. **Intent**: write `RekeyTo = <n>` into `o`'s section. The id is chosen once and survives a
   crash, so a resumed step never makes a second id. It is drawn under the `writing` lock against
   every instance id on the node, the `RekeyTo` values already written included.
3. **Read** the old unit's boot state (`GetUnitFileState`, the SCM start type) and whether it is
   running. Write both into the section as `RekeyBoot` and `RekeyRun`.
4. **Stop** `o` if it runs, and wait for it to stop. Its `ExecStop=` saves the slots into `o`'s
   state folder; Windows' parent saves them as it stops.
5. **Move** the default state folder `.../state/<o>` to `.../state/<n>` (one rename, the same
   filesystem; skipped when `n` already exists, which is the resumed case). A `StateDir` the user set
   is no id path and does not move. On Windows the logs `llama-server@<o>.log` and `.previous.log`
   are renamed, each on its own: a missing one is nothing to do, an existing target keeps both and is
   logged, and a rename that fails (a reader holds the file) is logged and the re-key goes on, since a
   log is no reason to keep an instance down. On Linux the journal history stays under `llama.cpp@<o>.service`
   (`journalctl -u llama.cpp@<o>` still reads it).
6. **Render** `models@<n>.ini` (and `launch@<n>.ini` once IP3c lands).
7. **Commit**: `instances.ini` with the section renamed from `o` to `n`, every key kept (label,
   instance profile, address) and `RekeyTo` replaced by `RekeyFrom = <o>`, written whole in one
   atomic write. This is the point after which `n` is the instance; `RekeyFrom` is how steps 8 and 9
   know the old id on a resume. The write requires that `o`'s section still holds `RekeyTo = <n>`
   (a client may have removed the instance during the stop's wait); otherwise the re-key stops there.
8. **Units**:
   - Linux: enable `llama.cpp@<n>` if `RekeyBoot` was enabled, and disable `llama.cpp@<o>`
     (`EnableUnitFiles`, `DisableUnitFiles`, `Reload`).
   - Windows: `set_boot_enabled(n, RekeyBoot)`, then `remove(o)`. The first already creates a missing
     service (`windows/scm.rs` `create` with `service_spec`, the function `start` and `sync` use) and
     opens an existing one, then sets its start type: idempotent, no `create` verb on
     `ServiceControl`. An existing service's command line needs no check here: only SYSTEM and
     administrators create services, and `sync` re-applies the spec at every manager start.
   - No ACE is granted or removed: the folders grant `NT SERVICE\ALL SERVICES` (`S-1-5-80-0`), which
     the new virtual account is in, by inheritable entries (`installer/llama.cpp.wxs`, the
     `EngineData*` components), and no code sets a per-instance one. A rename inside one parent
     keeps them.
   The stop of `o` that precedes this is bounded as step 4's; past the bound it is an error, the
   record keeps its keys and the next manager start resumes here.
   `models@<o>.ini` and `launch@<o>.ini` are deleted after it.
9. **Start** `n` if `RekeyRun` was set, then drop `RekeyFrom`, `RekeyBoot` and `RekeyRun` in one
   write.

**Crash safety.** At the next start:
- A section still named `o` with `RekeyTo` resumes from step 3, using the kept `RekeyBoot` and
  `RekeyRun` when present. Stopping is idempotent, and a move whose target exists is skipped.
- A section `n` holding `RekeyFrom` resumes from step 8, with `o` its value. A `RekeyTo` that is no
  generated id, a `RekeyFrom` that is no valid instance id, or a `RekeyFrom` without both other keys
  is an error, logged, and nothing is touched (the values build paths and unit names).
- No sweep of units or files named by ids outside the record (not built on Linux, and not wanted):
  step 8 removes what the re-key left, and a sweep would turn a lost `instances.ini` into a stopped
  server. Windows' `sync` does stop and delete such services, at every start whose record reads and
  names at least one instance; their files stay.
- **A lost `instances.ini`** (accepted, 2026-12-03). The engine's reinstall restores the shipped
  `[default]` (port 9931), which is re-keyed to a new id. The old ids' pools, profiles, renders and
  state folders stay; on Linux their units keep running and stay enabled, with no row. The new
  instance names the profile `default`, which a re-keyed pool does not hold, so it does not converge.
  `port_taken_by_engine` reads the record alone, so an instance given the old port is accepted and
  fails to bind. Recovery: before the reinstall, put back `instances.ini` or a section under each old
  id (the folders and `systemctl list-unit-files 'llama.cpp@*'` name them); `systemctl disable --now
  llama.cpp@<id>` for one that is not wanted.
- Only what was running is restarted, once.

**The event.** It all happens in the deploy that installs the manager carrying UL0, at the
manager's start: the user's go-ahead for that deploy is the go-ahead for stopping and starting the
running instances once. The coordinator's standing deploy go-ahead does not cover this, because it
restarts llama-server.

**Before that deploy:**
- Strata's unit must order on `After=llama.cpp.target` (RS2, built) instead of
  `llama.cpp@default.service`, which stops existing. That is a change in the strata-framework
  project.
- opencode and Strata reach the instances by port, which the re-key keeps.
- The web UI's bookmarks with old ids stop resolving.

**Restore** (IP9 documents it as one script): stop and disable every `llama.cpp@<n>`; put back
`instances.ini.pre-uuid`; move each `state/<n>` back to `state/<o>`; enable the old units that were
enabled; start what should run. On Windows the services are re-created under the old names by the
manager's sync. Type-checked only, so the Windows path is first run in GR4's CI.

**Slices** (moved to **2.99.2** by the user's scope freeze of 2026-11-27; they follow the instance
profile slices of 2.99.1):
0. **UL0** (`pai-manager`, test first): the re-key above. Done when: a fixture with `default` (enabled, running) and `inkling` (disabled, stopped) ends with two generated ids, the labels and addresses kept, `default`'s state folder moved, the new `default` enabled and started once, `inkling`'s new unit disabled and not started, the old units disabled, the old renders gone; a crash injected after steps 2, 4, 7 and 8 completes to the same end with one start; the `ServiceControl` and the clock are fakes. **Real-machine check**: the deploy with the user's go-ahead, then `systemctl list-units 'llama.cpp@*'` shows two units named by 8-hex ids, Strata served.
1. **UL1** (`pai-core`, `pai-manager`, test first): the id generator; the new `CreateInstance`; the
   per-engine port rule in `CreateInstance` and `SetInstanceAddress`; the label form rule;
   `instance_display`, with display names in refusal arguments; the `ListInstances` fields. Done when:
   a create with no port gets 8581, then 8582; a second instance on a held port is refused naming the
   holder's display; a label `llama.cpp :9000` is refused; an id is 8 hex digits and valid; a drawn id that clashes with an existing one is drawn again (a
   seeded fake source); two concurrent creates get different ids.
2. **UL2** (`pai-bff`, contract, with IP4): `POST /api/instances` `{instanceProfile, label?,
   hostname?, port?}` answering 201 `{id, port, display}`; `display` on every instance row; the URLs
   keep the id.
3. **UL3** (`fe`, brief 16's 17f revised and the Overview, with IP6): no id anywhere on screen; the
   heading and tiles show the display name; the create form has no id field.
4. **UL4** (`pai-cli`, with IP7): the instance selectors and display names in output.
5. **UL5** (docs agent): the id rule and the display name in the bff README, the packaging guide and
   AGENTS.md.

The Windows virtual account length is checked at GR4's Windows CI run (the user starts it).

#### Amendment: generated ids for every profile, names as editable fields (user, 2026-11-27): accepted (user, 2026-11-27)

**The requirement** (user, 2026-11-27, reversing the coordinator's "names plus a Rename verb", RN).
Every profile kind (server, instance, model) gets a hidden generated id, by the rules of "Amendment:
generated ids" above. Every reference holds the id; the display name is one editable value, so a
rename touches that value and nothing cascades.

**Where the id and the name live:**

| Kind | Id | Name | References to it |
| --- | --- | --- | --- |
| Server profile | the file name, `server@<id>.ini` | `Name` in `[Server]` | `ServerProfile = <id>` in `instance-profiles.ini` |
| Model profile | the section header in `models.ini`, `[<id>]` | the key `display-name` in that section; not a llama-server argument, and stripped at the render | the entries `[<p>/<m>]` of `instance-profiles.ini`; the tag record's sections |
| Instance profile | the section header in `instance-profiles.ini`, `[<id>]`, and the prefix of its entries `[<id>/<m>]` | `Name` in `[<id>]` | `InstanceProfile = <id>` in `instances.ini` |
| Instance | the section header in `instances.ini` (above) | `Label`, as today | none |

An id is 8 random lowercase hex digits, the rule of "Amendment: generated ids" above (for example
`server@b07d41aa.ini`). It is valid as a file name, an INI section, an entry half (no `/`) and a unit
name. It is drawn under the `writing` lock against every id of the same kind on the node, and drawn
again on a clash.

**Invariant: an engine never sees a profile id** (user, 2026-11-27, a firm rule). Profile ids live
only in the manager's own source files and their references: `models.ini`, `instance-profiles.ini`,
`server@<id>.ini`, `instances.ini`, the tag record and `rekey-map.ini`. Every file an engine reads is
rendered with the display names resolved. That covers `models@<id>.ini`, `launch@<id>.ini`, and any
file a later engine loads.
- **The render** writes each model section's header as the model profile's name, and leaves out the
  name keys (`display-name`, `Name`, `ServerProfile`, `InstanceProfile`). The launch argv likewise
  carries no profile id.
- **The test:** every rendered file and every launch argv in the manager's tests holds no substring
  that is a profile id of the fixture. Each render slice pins it (UR1, UR2, IP3c).
- **What the rule does not cover, confirmed by the user (2026-11-27):** the *instance* id still names the
  render files themselves (`models@<id>.ini`), the unit, and the state and log paths the launch passes
  (`--slot-save-path .../state/<id>`). Those are names of places, not profile references, so they
  stay. Rendering them by name would make a rename move folders, which the id was introduced to
  avoid.

**Names.**
- Unique per kind on the node, ignoring case.
- Server and instance profile names follow the label text rule: 1 to 64 characters, no control
  characters, no `;` or `#`.
- **A model profile's name is the model name clients send**, so it keeps today's model profile id
  rule (`checks::model_profile_id`: `a-zA-Z0-9.-_`). The render writes each section's header as
  that name: `[<display-name>]`, with the `display-name` key left out. llama-server's router serves
  a preset under its section name, so opencode's `"model": <name>` keeps working.
- A rename of a model profile changes the name it is served under at each instance's next start
  (drift). Outside clients follow by hand.
- **Keeping the old name for a while: not possible in router mode.** The router controls the model
  alias and removes or overwrites it at load ("some arguments are controlled by router (e.g., host,
  port, API key, HF repo, model alias)", `tools/server/README.md`, presets, llama.cpp v1.0.0). A
  second section under the old name would load the model twice.
- **Recommended**: the rename answers the instances that serve the model, and the page warns before
  the rename lands: "Clients that ask for `<old>` must be changed to `<new>`".

**Addressing and showing.**
- The bff addresses every profile by its id in URLs (`/api/profiles/server/{id}`,
  `.../model/{id}`, `.../instance/{id}`, `.../instance/{p}/models/{m}`): an opaque handle, as for
  instances. Every row and page carries `name`. A create takes `name` and answers the new id. A
  rename is `PUT .../{id}/name {name}`, a manager `Set<Kind>ProfileName(As)`, one value written, no
  revision needed beyond the name's uniqueness.
- `pai` takes profiles by name, resolved through the lists, and prints names.
- The manager puts names, never ids, into refusal arguments.

**Records that cite a model profile.**
- bench.db's runs store the profile's name and its keys at record time: a historical fact, kept as
  it is. A later rename does not rewrite history.
- Joining runs across a rename needs the id beside the name: a nullable column for new runs, a
  `schema.sql` change in the public database. It is recommended, but after 2.99.1.
- The tags record (`model-tags`) is keyed by the id.
- The `optimize-preset` skill and the guides cite names, as history.

**macOS** keeps `pai`'s per-user `models.ini`, read by llama-server directly. It has no manager and no
render, so it is untouched: its section names stay the served names.

**The migration (step 0 of UL0's re-key, before the instances, at the same manager start).**
1. **Backup** once as `<name>.pre-uuid`: `models.ini`, `instance-profiles.ini`, every
   `server@<valid id>.ini`, `instances.ini` (shared with UL0's backup), and `manager.ini` in its own
   directory when it exists. Not the tag record (MT1 creates it after this, keyed by id), nor
   `models.ini.disabled` or `assignments.ini` (`migrate_model` retires and backs those up).
   1b. **The node's models folder**: fill `manager.ini` `[Node] ModelsDir` from the server profiles
   ("One models folder for every engine" (6), slice F2).
2. **Intent**: write the map `rekey-map.ini` with one section per kind and `old = <new id>` lines,
   every new id chosen once. A resumed step reuses it. Each id is drawn under the `writing` lock and
   checked against the existing ids of its kind and against every id already drawn in the same pass,
   so the map never holds a clash.
3. **Apply the map**, each rewrite idempotent (an old name present is mapped; a new id is left
   alone):
   - `models.ini`: header `[old]` becomes `[<id>]` with `display-name = old` added;
   - `server@old.ini`: written as `server@<id>.ini` with `Name = old`, then the old file is
     removed (skipped when the new one exists);
   - `instance-profiles.ini`: headers, entry prefixes and halves, `ServerProfile` values, plus
     `Name = old`;
   - `instances.ini`: the `InstanceProfile` values.
4. **Render** every instance. Each section's header is its name, the old id, so **the served names
   and the render's key sets are unchanged**.
5. **Remove** `rekey-map.ini`, then go on to the instances' re-key (UL0 steps 1 to 9).

A crash anywhere before step 5 resumes by applying the map again. The restore script puts back the
`.pre-uuid` files and removes the `server@<id>.ini` files the map names.

**Slices** (replacing RN):
1. **UR1** (`pai-core`, pure, test first): the shared id generator; the name keys and rules per kind;
   the render header from `display-name` with the key stripped; the map apply function. Done when:
   applying the map to a fixture install gives renders with the same served names and key sets; a
   second apply changes nothing.
2. **UR2** (`pai-manager`): UL0 step 0 with the backups, the map and its resume; every method
   addressing by id; `SetServerProfileName`, `SetModelProfileName`, `SetInstanceProfileName` with
   the uniqueness and text rules; names in refusal arguments; the tag record by id. Done when: a
   rename writes one value and every render keeps its bytes except the renamed model's header; a
   crash after each step of step 3 completes with the same ids.
3. **UR3** (`pai-bff`, contract, with IP4): ids in URLs, `name` on rows and pages, creates by name,
   the `name` routes.
4. **UR4** (`fe`, briefs 05 rename, 16, 22 and 26, with IP5 and IP6): no id on screen; names edited in
   place; the model rename warning.
5. **UR5** (`pai-cli`, with IP7): name selectors and names in output.
6. **UR6** (bench, after 2.99.1): the id column for new runs, through the `bench-spec` and schema
   review.
7. **UR7** (docs agent, with IP9 and UL5).

UR1 to UR5 and UR7 land in **2.99.2** (the user's scope freeze, 2026-11-27), with UL0 in the same deploy (the user's go-ahead and the one
restart of the running instances). UR6 follows.

#### Amendment: UR2, F2c, F3b, F3c, F5 and UL0 resliced (2026-12-02)

Read at `66b94233`; line numbers are `crates/manager/src/manager/service.rs` unless named. It replaces
the slices UR2 to UR5 and UL0 above and F2c to F5 of "One models folder" (7); their rules stand.

**The idea.** An old name is a valid id. So everything that shows names can be built and installed
before anything is re-keyed: the name of a profile is its name key, else its id. The migration is
built whole beside it, called by tests only. Two last slices call it.

**What the code says that the design did not:**
- **The apply overwrites a name.** `apply_map_models`, `apply_map_instance_profiles` and
  `apply_map_server_file` (`crates/core/src/profile_ids.rs`) set the name key to the old id, so a
  name set before the re-key would be lost. N1 makes them keep an existing name.
- **A whole-file save loses a name.** The bff rebuilds `server@<id>.ini` from its fields
  (`server.rs` `body_to_file`) and `pai` renders a model section, both without the name key. The
  manager must carry the names over (N2), and the copies must not copy one (`cloned_section` 4642,
  `copy_server_profile` 1942, `renamed_section` 5121).
- **The manager's start cannot wait for a stop.** The unit is `Type=dbus` with systemd's 90 s start
  timeout, `start_up()` runs before the bus name is owned (`dbus.rs` 1713), and a stop may take the
  two windows of 250 s. So the instance re-key runs on a thread **after** the name is owned (pipe
  served, on Windows). Stop and start only queue a job (`unit_job`, `dbus.rs` 1490), so the wait for
  the stop is a poll of `status`. A start queued before the manager is up would wait for it (the
  instance unit is `After=private-ai-manager.service`).
- **The engine's package recreates `server@default.ini`.** `copy_missing_defaults`
  (`xtask/src/linux/system_files.rs`) and `DefaultServerIni` (`installer/llama.cpp.wxs` 225) copy it
  whenever it is missing, which it is after the re-key: a stray profile at every engine upgrade (D1).
- **An engine package upgrade starts instances by the recorded unit name** (`RECORD`,
  `start_recorded_instances`). Installed in one transaction with the re-keying manager, it could
  start an old id. It is installed first, on its own.
- **Windows `sync` runs before `start_up`** (`windows/entry.rs` 130): after a crash past the commit
  it deletes the old service and creates the new one with the default start type. `RekeyBoot` in the
  record is what restores it; no new SCM call is needed beyond `set_boot_enabled` and `remove`.
- **The tag record does not exist yet**, so "the tag record by id" leaves UR2. MT1 is built after it
  and creates `model-tags.ini` keyed by the id; UR2 leaves nothing for it but ids that never change.

**Slices.** N, V and M are deployable one by one ("yes"). Order within a letter matters.

1. **N1** (`pai-core`, `profile_ids.rs`). `display_name(keys, kind, id)`: the trimmed name key, else
   the id. The three apply functions write a name only where there is none, also on a section
   already at its id. `is_generated_id` in `ids.rs` (8 of `0-9a-f`). Done when: a fixture with a
   name set before the map keeps it; a second apply changes no byte. **Yes.**
2. **N2** (`pai-manager`). In `check_and_write` (1445), for `ServerProfile` and `Models`, before the
   checks: a section of the file on disk keeps its name key (present, absent and value) whatever the
   contents say; an unreadable file refuses (as 1331 does for the key). The three copies drop it.
   Done when: a save without the key keeps it; a save with another value keeps the disk's; a copy
   has none. **Yes.**
3. **N3** (`pai-manager`, `service.rs` only, beside 1773). `set_server_profile_name`,
   `set_model_profile_name`, `set_instance_profile_name`, answering `Affected` for a model: gate,
   `writing` lock, `check_name`, `check_names_unique` against the display names of the kind except
   its own, one `ini::text::set_key`, the write and the render pass, one action record. Done when:
   one line of one file moves; only a model rename moves a render, and only its header; a clash in
   another letter case writes nothing; a non-member is refused. One method per coder run. **Yes.**
4. **N4** (`pai-core` client, `pai-manager`). The three verbs with `As`, and `ProfileNames` with
   `As`: rows `(kind, id, name)`, gated as a read of `models.ini` (`control`, quietly). Two runs:
   D-Bus (`manager/dbus.rs`, `client/dbus.rs`), then the pipe (`manager/pipe.rs`, `client/pipe.rs`);
   `client.rs` default bodies, so no fake changes. No existing row type changes. Done when: each
   transport round-trips each verb, and a refused caller reads nothing. **Yes.**
5. **N5** (`pai-manager`). Creates that draw the id: `create_server_profile_named(engine, name,
   from)`, `create_instance_profile_named(name, server_profile, from)`,
   `create_model_profile_named(name, from, values)`, each answering the id (an empty `from` is a new
   one; else a copy). Each reuses the body of today's create or copy under the same lock, with the
   id drawn as `generated_id` (2977) does over the ids of its kind. The old verbs stay. One method
   per run; then **N5t**, the transports, as N4. Done when: 8 hex digits, the name written, a clash
   refused with nothing written, a taken draw drawn again. **Yes.**
6. **N6** (`pai-manager`). Refusal arguments that name a profile carry its display name
   (`NoServerProfile`, `NoInstanceProfile`, the in-use and assigned refusals: 1652, 1901, 2089,
   `entry_profile_owners` 4691). An id with no section is echoed as given. Done when: each refusal
   names a named fixture by its name; with no name key, today's texts. **Yes.**
7. **V1** (`pai-bff`; UR3 with UL2's rest): `name` on rows and pages from `ProfileNames`, `PUT
   .../name` for each kind, creates through N5, `serverProfile` and the like as ids. The boot flag
   per item. **V2** (`fe`; UR4, UL3, brief first): names shown, ids never, rename in place.
   **V3** (`pai-app`, `pai-cli`; UL4): `INSTANCE` (`server_control.rs` 18) becomes a resolution: the
   `--instance` given, else the only instance, else `default` **while one exists**, else ask; also
   `bench/sweep.rs` 1277, `slot_state.rs` 329 and 365, `cli.rs` 1125 and 1134, the unit and log
   names (609, 916). **V4** (`pai-cli`; UR5): profiles by name. All **yes**, each in runs of one
   file group. V1 to V4 must be in before M8.
8. **M1** (`pai-manager`, new `manager/rekey.rs`). `draw_map(dir, random)`: reads the three pools,
   maps every id that is not generated, checks each draw against the kind's ids and the map's own,
   and writes `rekey-map.ini` whole (temporary file, synced, rename). Ids of one kind that differ only in case are
   **all** left unmapped and logged: `mapped` ignores case, so mapping one would rewrite the other's
   references. Only a hand-edited file holds them. An existing map is read back
   and extended, never redrawn. Plus `parse` by `profile_ids`. Done when: a crash before the rename
   leaves no map; a second call answers the same ids. **Yes** (nothing calls it).
9. **M2** (`rekey.rs`). The backups: `.pre-uuid` once, through the temporary-and-rename of
   `ensure_backup` (5193), of the files UR's migration step 1 names that exist; `manager.ini`'s path is a
   parameter, its directory is not the pools'. Done when: an existing backup
   is kept; a failed copy stops before the map. **Yes.**
10. **M3 (F2c)** (`rekey.rs`, `node_config.rs` read only). The fill, as (7) item 7, before the map,
    so ids are the old names. The `default_profile` given to `fill_folder` is the `ServerProfile` of
    the instance profile of instance `default`, read from `instances.ini` and `instance-profiles.ini`
    in the given directory (the rule of `paths::instance_server_profile`); when that names no
    existing server profile, the first instance in record order that resolves, else the first
    server profile by id. Never the server profile named `default` as such. A blank `ModelsDir` is no line. When
    `fill_folder` answers `None` the caller writes the old folder if it exists and is not empty; that
    folder is a **parameter** (`paths::instance_models_dir()` in production), so no test sees this
    machine's. Done when: its cases, a `default` running `embedding` beside another `server@default.ini`, and a failed write stops before the map. **Yes.**
11. **M4** (`rekey.rs`). `apply_map(dir, map, group)` in this order: every `server@<new>.ini`
    written, `instance-profiles.ini`, `models.ini`, `instances.ini`, the old server files removed,
    the map removed. **A reader between two writes must not matter**: it runs before any service
    answers, under `writing`. Done when: the fixture's renders are byte-identical before and after;
    a crash injected after **each** of those writes (a writer seam that fails at the n-th call) ends,
    on the next run, in the same bytes; `migrate_model` on the result changes nothing. An unclean
    leftover `server@<old>.ini` whose new file exists is removed. **Yes.**
12. **M5** (`rekey.rs`). The instance record steps, pure file and text: `RekeyTo`, `RekeyBoot`,
    `RekeyRun` written, the commit (`RekeyTo` becomes `RekeyFrom`), the drop. They are in neither `list` nor a render, and
    `ensure`-style reads ignore them. Done when: each text step is idempotent. **Yes.**
13. **M6** (`rekey.rs`). `rekey_instance` over `ServiceControl`, one instance, given its old id; the new one is its `RekeyTo`, or the section
    whose `RekeyFrom` is the old id (exactly, never "a section with `RekeyBoot`"): 3 read boot and run;
    4 stop (not asked again of one that is already stopping: the SCM refuses a control then) and poll `status` until `Inactive` or `Failed`, at most 620 s (two windows of 300, what
    is installed now, plus 20), else leave the instance as it is with `RekeyTo` and log it; 5 move
    the state folder; 6 render; 7 commit; 8 stop the old id again (a user may have started it), set
    the new boot flag, `remove` the old id; 9 start the new id if `RekeyRun`, drop the keys, remove
    the old pair. The clock and the sleep are injected. Holds `writing` per instance, not across the
    start. Done when: the UL0 fixture; a crash after **2, 3, 4, 5, 7, 8 and 9's start** ends the same,
    with one start; a stop that never ends moves nothing; after the commit it is an error and the keys
    stay; two instances mid re-key, both committed, or one committed and one not, each resume to their
    own ids; a section removed during the wait ends with no commit, no start. A failed render leaves
    the folder moved and commits nothing. The manager never writes `applied`: the folder belongs to the
    instance's account, so root would follow a link planted there, and `create_dir_all` would leave a
    root-owned folder the launch cannot write. The launch records it at step 9's start; a stopped
    instance may show `pendingRestart` until its next start. **Yes.**
14. **D1** (`xtask`, `installer`; llama.cpp's package). `server@default.ini` joins the pair: copied
    only when `instances.ini` is missing (deb, rpm, MSI condition). Done when: the package text tests
    say so. **Yes.** It must be installed before or with M7.
15. **F3b** (`pai-cli`): as (7) item 8; its refusal names `manager.ini`, which is already read.
    **Yes.**
16 to 19 were built and installed on this node on 2026-12-03 (framework at 83679d3f, after llama.cpp
1.1.0+pai3; the result: `PLAN.md` step 10, 2.99.2 item 5). Their notes on not installing are as
written before.

16. **M7, the wire of the profiles** (`pai-manager`). `start_up` (3300) runs, after `migrate_model`
    and before the renders, M2, M3, M1, M4 under `writing`; a failure is reported as a migration
    failure, leaves the rest alone and **skips M8**. The Windows CI steps that look for
    `server@default.ini` after a manager start change with it. Done when: through `start_up`, a tree
    of names ends in ids with the same renders, and a second start writes nothing. **Not alone**: it
    migrates real data, with the user's go-ahead. No instance stops.
17. **F3c** (`pai-bff`, `fe`): as (7) item 9. **Not before M7 is installed**: it deletes the line
    the fill reads.
18. **F5** (`pai-core`, `pai-app`, `pai-manager`): as (7) item 10. **Not before M7**; installed
    alone it marks every instance `pendingRestart`, which M8's restart clears.
19. **M8, the wire of the instances (UL0)** (`pai-manager`, then `pai-bff` one line). `dbus::serve`
    and `windows::entry` spawn, after serving, the loop over the record's non-generated ids and, first, the sections with
    `RekeyFrom` (called with that value); one failure is logged and the loop goes on; nothing
    when M7 failed. `PROTECTED_INSTANCE` goes (422, 3075; `bff/src/instances.rs` 63). Done when: the
    two entries call it after the name is owned, and the loop's fixtures pass through it. **Not
    alone**: it stops and starts the running instances.

**Deployable** (done: the migration is installed here since 2026-12-03, so main is deployable): 1 to 15
each on their own, in order. 16 to 19 are the migration. Main was
undeployable only from 16's commit to 19's, and 16 to 19 are small. The two wires can also be two
deploys (a question below).

**Crash and resume, in one place.** Profiles: before the map, nothing has moved but backups; with
the map, the apply repeats to the same bytes; the map gone, done. Instances: `RekeyTo` in a section
resumes from 3; `RekeyFrom` in a new section resumes from 8. A map or a `Rekey*` key
is the only state, and both are on disk before the step they guard. The manager never draws twice.

**What the deploy had to check on this machine first (read-only, seen 2026-12-02; history since the
deploy of 2026-12-03).**

| Fact | Seen | What must hold |
| --- | --- | --- |
| Instances | `default` (label embedding, port 8581) active and enabled; `inkling` (label llm, port 8580) inactive and not enabled | Re-read `systemctl list-units 'llama.cpp@*' --all` and the `wants/` links; the result must have the same one running and enabled |
| Ports | 8580 and 8581 listen; `default` holds 8581, and 8580's process is not readable without root (`inkling` is inactive and `maya-hip` active) | Nothing re-keyed may be started on 8580 |
| Strata | `/etc/systemd/system/strata.service` has `After=llama.cpp.target`; disabled. `maya-hip` (active) and `maya-cuda` (inactive) order on `network-online.target` only; no unit file names `llama.cpp@default` | Unchanged |
| The stop (met 2026-12-03 with 1.1.0+pai3: 250 s, `SuccessExitStatus=SIGKILL`, both stops clean) | Then: the installed unit had `TimeoutStopSec=300` and no `SuccessExitStatus=`: S2 and F4b were in no installed package (`llama.cpp` 1.1.0+pai2) | llama.cpp's package installed first; then `systemctl show` gives 250 s and SIGKILL, and the journal of that stop is read for PLAN item 3 |
| Files | `server@embedding.ini`, `server@llm.ini` (0640, not readable without root); no `server@default.ini`; three model profiles; two instance profiles | Their `ModelsDir` read with `sudo` before: equal, or the conflict known. Free space for the backups |
| State | `state/default` and `state/inkling` under the data root, same filesystem | `ls` after: the new names, the old gone |
| `applied` | not read | `pendingRestart` false for `default` before the deploy, so a drift afterwards is the deploy's |
| Clients | opencode goes through a proxy by name, not by id | Unchanged (ports kept) |

**Install order**: llama.cpp's package alone (one restart of `default`, on S2's unit), the checks,
then the framework's packages (the migration, one more restart). Installed the other way, or
together, the engine's postinst may start the old unit name.

**Decisions that were the user's** (closed by the deploy of 2026-12-03; 3 is what was
built, and the user may still change it).
1. One deploy for 16 to 19 (their words of 2026-11-27: one migration), or two: M7 alone first (files
   only, no restart, renders compared byte for byte), then F3c, F5 and M8. Recommended: two, the same
   day; the data model still changes once.
2. The go-ahead for the deploy, with **two** restarts of `default` (the embedding server), not one.
3. macOS keeps `models_dir` ((7)): blocks F5 and F3b.
4. The old ids in `pai`: after M8 a node with two instances asks for `--instance` (decided
   2026-11-27); scripts that call `pai server` with no target stop working here. Confirm.

### ROCm host memory as GTT (user, 2026-11-24): accepted (user, 2026-11-24), every instance, confirmed under load

The finding and its measures are `PLAN.md` "ROCm host memory as GTT, under test": with
`HSA_USERPTR_FOR_PAGED_MEM=0` and `HSA_SVM_FOR_PAGED_MEM=0`, ROCm's paged host memory is driver GTT
(libhsakmt `fmm.c` `fmm_allocate_host_gpu`), so compaction and reclaim no longer evict the process's GPU
queues. Both must be `0`: `HSA_USERPTR_FOR_PAGED_MEM=0` alone falls back to SVM, which reclaim moves too.
**Decision (user, 2026-11-24): both variables on every instance, every backend.**

- **Where: the launch, not the unit.** `pai_core::launch::env_vars` already turns server profile keys
  into llama-server's environment (`ROCBLAS_USE_HIPBLASLT`, `GGML_CUDA_*`), inherited by the router's
  per-model children, and `launch_command` serves both `run-instance` (Linux exec, Windows child) and
  the macOS spawn. The unit's `Environment=` (llama.cpp's package) was the other option: rejected, it is
  Linux only, needs an engine package release, and could not be turned off per instance.
- **Every backend**: the two variables are read only by ROCm's runtime (libhsakmt); CUDA, Vulkan and
  Metal never read them (preference: one rule, no backend detection; harmless where unread). Windows: the
  HIP SDK there does not run on libhsakmt/KFD, so no effect is expected (unverified; the type check is
  all that runs there).
- **Turning it off**: a server profile key `RocmHostMemoryGtt` (bool), unset or `true` exporting both
  as `0`, `false` exporting neither (the runtime's defaults return). Why a switch: that memory is no
  longer swappable and GTT is capped near half the RAM, so a large pinned host allocation can fail
  where it used to succeed. The key follows `RocblasUseHipblaslt`'s pattern (commented line in the
  render, the bff's key list, `checks.rs`' bool rule); the web Server page shows it with the designer's
  wording.
- **Confirmed under load** (Strata, 2026-11-24): 0 KFD evictions from 20:41 to 21:33 through two
  Playwright runs and a cargo build (`PLAN.md` "ROCm host memory as GTT"). The docs state it as measured
  there, with that date; no "under test" mark.

**Slice GT1** (test first; Linux, Windows type-checked). `ServerConfig.rocm_host_memory_gtt:
Option<bool>`, read and rendered as `RocmHostMemoryGtt`; `env_vars` exports
`HSA_USERPTR_FOR_PAGED_MEM=0` and `HSA_SVM_FOR_PAGED_MEM=0` unless it is `Some(false)`; the bff's server
keys and `checks.rs` take it. Done when: a profile without the key, and one with `true`, launch with both
variables `0` (the `launch_command` env, also through `instance_command`); `false` launches with
neither; the render writes the key only when set and its commented default line otherwise; the bff reads
and saves it and refuses a non-bool 422 with `field`; each crate's clippy and fmt green. Check on this
machine after the deploy and the user's next instance start (starting llama-server is the user's):
`/proc/<pid>/environ` holds both; `/proc/<pid>/smaps` shows no large `/dev/zero (deleted)` rw-s
mappings; `/sys/class/kfd/kfd/proc/<pid>/stats_*/evicted_ms` stays flat under load.

## ROCm instances load models with `load-mode = none` (GT5, accepted 2026-11-25)

Why (`PLAN.md` "ROCm host memory as GTT", GT4): on the R9700s an mmapped model's weights are pinned
by ROCclr and registered as SVM ranges whatever GT1's variables say (722 MiB for a 0.6B Q8_0
embedder), and compaction and reclaim evict them (about 1.5 s per GPU per hour). With `load-mode =
none` the same embedder registered 147 MiB and had 0 ms of evictions over 3 h. The user's decision
(2026-11-25): `none` is the default on ROCm, changeable per model profile, plus a guide.

- **What is ROCm** (Linux only; Windows and every other node unchanged): the instance's server profile
  `Devices` names a device whose backend is `rocm` (`devices::backend_of`), or leaves `Devices` unset
  (every card) and the engine's installed backends (`versions::installed`, the package files) hold
  `rocm`. `Devices = none` (CPU) or a list of only Vulkan or CUDA devices is not ROCm. Rejected: the
  engine's `--list-devices` probe, which spawns the engine at every render, the manager's start among
  them, for an answer the two files already give.
- **Where**: the manager's render of `models@<id>.ini` (`render_all_locked`, `render_of`), the one
  place that already knows the instance. For a ROCm instance whose pool `[*]` carries no `load-mode`,
  the render's `[*]` carries `load-mode = none` (the `[*]` section is created when the pool has none).
  The pool files are never written. An explicit value wins by llama-server's own precedence: a model
  section over `[*]`, and the launch passes no `--load-mode` (`launch.rs` keeps it per preset).
  Rejected: an env `LLAMA_ARG_LOAD_MODE` or a router flag in `launch.rs` (a command line beats every
  preset value, so the per-profile choice would be lost); writing the key into the pool (the pages
  would then show a value nobody chose, and a profile moved to a Vulkan instance would keep it). Every
  served-file write re-renders, a server profile save and an instance's profile switch included, so a
  change of `Devices` takes effect at the instance's next start.
- **The trade-off**: with `none` the weights are read into anonymous memory, not the page cache, so
  tensors a profile keeps on the CPU (`n-cpu-moe`, `override-tensor` to `CPU`) are no longer shared
  or dropped under pressure, and the load reads the whole file. Applied on every ROCm instance anyway:
  the evictions stall every model, and the profile that wants `mmap` sets it on its page. Rejected:
  applying it only when every weight is on the GPU (the render would have to judge the tensor rules).
- **What the pages show**: the pool's value, as now; an unset `load-mode` is shown with a hint saying
  it means `none` on a ROCm instance and `auto` elsewhere (static wording, no new API field; the
  designer words it, GUI and web).

**Slice GT5a** (test first; `pai-manager`, Linux; Windows type-checked). The render adds `load-mode =
none` to `[*]` for a ROCm instance as defined above. Done when: an instance whose profile names
`ROCm0` renders it; unset `Devices` with a `rocm` backend file renders it, without one does not;
`Devices = none` and `Vulkan0,Vulkan1` do not; a pool `[*]` with its own `load-mode` is copied as it is
and nothing is added; a model section's `load-mode = mmap` is kept; the pool files are byte-for-byte
unchanged; a server profile save that adds `ROCm0` re-renders with the line; on Windows nothing is
added; clippy and fmt green. Check after the deploy and the user's next instance start (starting
llama-server is the user's): `models@default.ini` holds the line; the embedder's KFD `evicted_ms`
stays flat under load.

**Slice GT5b** (designer brief first; web UI, then the GUI's model profile tab): the unset hint on the
`load-mode` field; strings only.

**Slice GT5c** (docs agent): the R9700 guide states the default, the GT4 measurement with its date and
when to set `mmap` instead.

## An instance is started once its router answers (RS, accepted 2026-11-25)

Why (the owner's requirement, relayed by the strata-framework agent): Strata moves to its own system
unit, `After=llama.cpp@default.service` with no `Wants=`, and sizes its expert cache on the VRAM free
at its start. Today `llama.cpp@.service` is `Type=exec` (`xtask/src/linux/system_files.rs`
`instance_unit`): the start job ends as soon as `pai-manager run-instance` has exec'd llama-server,
before the router listens. The unit's main process is llama-server (`run-instance` execs it), and
`save-slots`, the unit's `ExecStop=`, reads the port from `$MAINPID`'s cmdline
(`crates/manager/src/manager.rs` `save_slots_target`); whatever signals readiness must leave both alone.

**The user's decisions (2026-11-25):**
- **Shape: `Type=exec` kept, plus `ExecStartPost={MANAGER_EXE} wait-ready %i`.** The start job ends only
  when that command exits, and `After=` waits for it ("the execution of ExecStartPost= is taken into
  account for the purpose of Before=/After= ordering constraints", systemd.service(5),
  https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html). The main PID,
  `save-slots`, signals and `Restart=` stay as they are; the manager's `Start` is unchanged (`StartUnit`
  returns its job at once, `dbus.rs` `unit_job`); the unit reads `activating` meanwhile
  (`UnitState::Activating`). Rejected: `Type=notify` with the manager as the parent (the main PID
  changes, `save-slots` and signal forwarding rebuilt), a poller forked before the exec, a llama-server
  patch.
- **Ready = the router answers `GET /health` with 200**, not the load-on-startup models loaded. The
  trade-off accepted: Strata may start 6 to 30 s before the embedder holds its VRAM (the router answers
  before its children have loaded), in exchange for a check that needs no preset parse and no model
  states. `/health` answers 200 `{"status": "ok"}` when ready and 503 while loading
  (`tools/server/README.md` "GET /health", llama.cpp v1.0.0); that page describes a single-model server,
  so what the router answers during its start is checked live in RS2 (unverified).
- **Deadline 10 min, then the start fails**: `wait-ready` exits non-zero, systemd marks the start failed
  and runs `ExecStopPost=` only, skipping `ExecStop=` (same page). The trade-off accepted: the start of
  the morning of 2026-11-25 (11 min 46 s, disk contention) would have failed. A non-zero exit is not
  abnormal, so `Restart=on-abnormal` does not restart it; `TimeoutStartSec=11min` is the backstop
  (a systemd timeout would be abnormal and restart a slow load, so the command's own deadline must come
  first).
- **No `-` prefix, so the package must not pair a new unit with an old manager** (an old `pai-manager`
  answers `wait-ready` with its usage text and a non-zero code: every start would fail). The llama.cpp
  packages keep not requiring the framework (the unit's `ConditionFileIsExecutable=` skips it with no
  manager), and gain `Breaks: private-ai-framework-core (<< V)` on the `.deb` and `Conflicts:
  private-ai-framework-core < V` on the `.rpm`, V the framework's workspace version (`Cargo.toml`
  `[workspace.package] version`, read by `xtask/src/common/version.rs` `framework()`), 2.99.1 by the
  user's decision of 2026-11-25: no bump, since no release shipped since and the only 2.99.1 core
  without `wait-ready` was this machine's, replaced by that day's deploy
  (Debian Policy 7.4, https://www.debian.org/doc/debian-policy/ch-relationships.html; RPM dependencies,
  https://rpm-software-management.github.io/rpm/manual/dependencies.html). The framework side needs
  nothing: a new manager with an old unit simply never runs `wait-ready`.
- `Restart=`: an automatic restart runs `ExecStartPost=` again, so units ordered after it wait again.
- **Windows: unchanged.** The SCM has no `After=` between Strata and an instance, and no consumer asks
  for it.

**`llama.cpp.target`: one name for every instance** (the owner's second request, 2026-11-25, relayed by
the strata-framework agent; `After=` takes no globs). Strata orders `After=llama.cpp.target` with no
`Wants=`; at boot the target is reached once every enabled instance's `wait-ready` has exited (the owner
accepts). Ordering holds between two jobs of one transaction whoever pulled them in
(systemd.unit(5) `Before=`/`After=`,
https://www.freedesktop.org/software/systemd/man/latest/systemd.unit.html), so the target only has to
be in the boot transaction and to be ordered after the instances.
- **Recommended (T0): ordering only.** `llama.cpp@.service` gains `Before=llama.cpp.target`, its
  `[Install] WantedBy=multi-user.target` unchanged; `llama.cpp.target` ships in llama.cpp's package,
  static (no `[Install]`), pulled in by a `multi-user.target.wants/llama.cpp.target` link the package
  ships under `/usr/lib/systemd/system/` (the way systemd's own static units are pulled in), so no
  enable step and no state. Nothing in the manager changes: `SetBootEnabled` keeps `EnableUnitFiles`
  and `DisableUnitFiles` on the instance (`crates/manager/src/manager/dbus.rs` `set_boot_enabled`),
  `BootEnabled` keeps reading `GetUnitFileState == "enabled"`, and the enabled instances' links in
  `/etc/systemd/system/multi-user.target.wants/` stay valid through the upgrade, as do the purge and
  `%preun` scripts that remove them (`system_files.rs` `INSTANCE_LINKS`).
- Rejected (T1): `[Install] WantedBy=llama.cpp.target`, so the target pulls the instances in and
  `systemctl start llama.cpp.target` starts them. It moves every enabled instance's link: the upgrade
  must re-enable each linked instance, `INSTANCE_LINKS` and both packages' removal scripts change, and
  the target itself needs enabling. Nobody asks for starting through the target; it can follow.
- **No `PartOf=`**: stopping or restarting the target must not stop the instances, which the manager
  starts and stops one by one (`StartUnit`/`StopUnit` per instance).
- What the target does not give: an instance started by hand after boot is not waited for by a unit
  already started, and a disabled instance is not in the boot transaction. Both as asked.

**Slice RS1** (test first; `pai-manager`, Linux; Windows type-checked). `pai-manager wait-ready <id>`:
the port and the address from `$MAINPID`'s cmdline: `--port`, or llama-server's default
(`server_cfg::DEFAULT_PORT`) when the launch left it out, as `slot_save::slot_target` does (`launch.rs`
omits `--port` for an unset `Port`); the address is `--host`, loopback for `0.0.0.0` or `::`, since an
instance bound to one LAN address does not answer on `127.0.0.1` (amended at the RS1 review,
2026-11-25). `GET /health` every 2 s, the HTTP read and the clock behind seams. Done when: 200 exits 0;
503 and connection refused are retried; the 10-min deadline exits non-zero with a journal line naming
the instance; a launch without `--port` polls the default port; a launch on a LAN address polls that
address; no `$MAINPID` exits non-zero at once; the argument parser takes the command beside
`run-instance` and `save-slots`; clippy and fmt green.

**Slice RS2** (test first; `xtask`, the instance unit and the llama.cpp packages): `ExecStartPost=
{MANAGER_EXE} wait-ready %i` and `TimeoutStartSec=11min` in `instance_unit`; the `.deb` `Breaks:` and the
`.rpm` `Conflicts:` on `private-ai-framework-core` below the workspace version (`<< 2.99.1` and
`< 2.99.1` today, taken from `version::framework()`, not a separate constant); `Before=llama.cpp.target`
in `instance_unit`, `llama.cpp.target` (a description, no `[Install]`) and its
`usr/lib/systemd/system/multi-user.target.wants/llama.cpp.target` link in llama.cpp's `.deb` and `.rpm`
(Component::Llama). Done when the unit test pins the three lines, the package tests pin both relations with the workspace version,
the target file and the link (a symlink to `../llama.cpp.target`; if a package format cannot ship the
link, its install script runs `systemctl add-wants multi-user.target llama.cpp.target` and its removal
undoes it), and `instance_unit`'s `[Install]` still reads `WantedBy=multi-user.target`. Live, after the
install and the user's reboot or restart: `systemctl list-dependencies --after llama.cpp.target` lists
`llama.cpp@default.service`, and `systemctl is-enabled llama.cpp@default` reads as it did before. Needs a llama.cpp package build and
install, beyond the framework-only deploy go-ahead. Check after the user's restart of
`llama.cpp@default` (starting llama-server is the user's): `systemctl status` shows `activating
(start-post)` until the router answers, then `active`; `curl -s -o /dev/null -w '%{http_code}'
127.0.0.1:<port>/health` answers 200 by then (and what it answered while the router started is noted
in the record).

**Slice RS3** (docs agent): the packaging guide's instance unit, the 10-min limit, and how another unit
orders itself after an instance (`After=` only).

## Instance profiles (user, 2026-11-26): accepted (user, 2026-11-26), the recommendations

The request (user, relayed 2026-11-26, for 2.99.1):
- An **instance profile** is one server profile plus a list of model profiles. Its page adds existing
  model profiles with a + and removes them with a minus.
- An instance is assigned one instance profile, so the same bundle can go onto several instances, on
  several nodes later.
- The Models list loses its on/off switches and becomes a plain list, and the model profile page
  loses its switch.

A data model change. The options, every place that reads or writes today's model, the invariants, the
migration and rollback and the director's view were laid out first; the user accepted the
recommendation on all six questions on 2026-11-26 (reference; the pool file; P1; O; backups plus a
documented restore; the migrated instance profile `default`). The decision and the slices close the
section.

### Today's model (checked 2026-11-26)

- `instances.ini`: one section per instance; `ServerProfile = <s>` names `server@<s>.ini`. It is read
  in one place, `paths::instance_server_profile`, which launch, `profile_file`, GT5's
  `instance_devices` and the address checks go through.
- `assignments.ini`: one section per instance. There is one key per model profile id (`on`, `off`,
  `inherit`), and `*` stands for the whole pool. `assign::render` cuts the pool into
  `models@<id>.ini`, and `assign::rows` computes what the page shows.
- The pool is two files. `models.ini` holds the switched-on profiles and `models.ini.disabled` the
  switched-off ones. `inherit` follows that switch.
- Exclusivity: one server profile per instance on a node. `SetServerProfile` refuses
  `ServerProfileInUse` when another instance holds the profile (`service.rs` ~1730), and
  `check_binding` refuses two instances on one address.
- The shipped defaults: the llama.cpp package ships `instances.ini` (`[default] ServerProfile =
  default`) and `assignments.ini` (`[default] * = inherit`) under `/usr/share/private-ai/llama.cpp/`.
  Its scripts copy them into `/etc/llama.cpp/` only when missing. llama.cpp's MSI does the same into
  `%ProgramData%\llama.cpp\config\`.

### What reads or writes today's model

| Place | What touches the model |
| --- | --- |
| `pai-core` | `paths.rs` (`instances_ini`, `instance_server_profile`, `instance_models`, the pool paths); `assign.rs` (`render`, `rows`, `assigned`); `checks.rs` (`models_disabled_file`, `model_profile_ids_free` across the two files, `instance-no-model-profiles`, the instance and server profile keys); `launch.rs` (`instance_command` through `instance_server_profile`); `client.rs`, `client/pipe.rs` (the wire of `SetServerProfile`, the assignment methods, the `ModelsDisabled` file kind) |
| `pai-manager` | `service.rs`: `check_contents` per pool file, `render_all_locked`/`render_of`, `set_server_profile` with `profile_holder`/`profile_in_use`, the assignment writes, `create_model_profile` (lands in `.disabled`), `delete_model_profile` (`model-profile-enabled`, `model-profile-assigned`), `create_instance`/remove, `DeleteServerProfile` (in use by an instance), `check_address`, GT5 `instance_devices`. Also `dbus.rs`, the Windows pipe and `windows/entry.rs` (render at start), `windows/logon.rs` (import), and the tests (`dbus_client`, `pipe_client`, `windows_sync`, `tests/mod.rs`) |
| `pai-bff` and the contract | `instance_profiles.rs` (17d `PUT /api/instances/{id}/profiles/server`, 17e `GET`/`PUT .../profiles/model[/{profile}]`); `model_profiles.rs` (`PUT .../{id}/enabled`, the `enabled` and `assignments` fields, create and delete); `POST /api/instances` (takes a server profile); tests `instance_profiles`, `model_profiles`, `model_profiles_switch`, `model_profile_read`, `model_profile_save`; `fe/briefs/api-contract.md` rows 84-94 and the association section |
| web UI | the Models list's switch, the model profile page's switch, brief 17d2 (the instance page's server profile switch, briefed, not built) |
| `pai` | `cli.rs` `model-profile enable/disable` and the listing's `enabled`, `cli.toml` |
| `pai-config` | `models_tab.rs` (the switch); `pai-app` `model_profiles.rs` (`set_enabled`, delete and rename across both files), `server_control.rs`, `linked_files.rs`, `migration.rs` (imports `presets.ini.disabled` as `models.ini.disabled`); tests `save_flow`, `control_lint`. macOS keeps its own per-user files and runs llama-server itself, with no instances |
| packages | `xtask/src/linux/system_files.rs` and `package.rs` (the defaults and the copy-when-missing scripts), `components.rs`; `installer/llama.cpp.wxs`, `xtask/src/common/msi.rs`, `ci_windows.rs`, `msi/tests/two_installers.rs` |

### Options

**Where the instance profile lives.**

| Option | Cost | Risk |
| --- | --- | --- |
| **A. A pool file `instance-profiles.ini`**, one section per instance profile: `ServerProfile = <s>`, `Models = a, b` (model ids hold no comma or space). `instances.ini` names it with `InstanceProfile = <p>` | One new `ConfigFile` kind, written only by manager methods under the `writing` lock, like `assignments.ini` today. The migration is a re-key of `assignments.ini` plus one line. `ini::text` helpers reused | Every profile shares one file: no per-profile revision, but every edit is a method under the lock, so none is needed |
| B. One file per profile, `instance-profile@<p>.ini` (like `server@<s>.ini`) | A directory scan and per-file CRUD, as server profiles have (`DeleteServerProfile`). The director copies one file | More file names in the engine folder; a new file kind with its own path rule and ACL; nothing that A lacks for one node |
| C. A section in an existing file: `assignments.ini` re-keyed by profile, with the server profile as a key | No new file | `ServerProfile` is a valid model profile id, so the key namespaces collide (a reserved id or a list form is needed); the file's name then lies |

**What an instance holds: a reference or a copy.**

| Option | Cost | Risk |
| --- | --- | --- |
| **R. Reference**: `instances.ini` names the instance profile, and every read resolves through it (`instance_server_profile` becomes profile, then server profile; the render reads the profile's `Models`) | One resolution function changes; a save of a profile re-renders every instance that uses it | A save reaches every instance using the profile at its next start; in-use rules for three kinds of profile |
| T. Template: applying an instance profile copies its server profile name and model list into the instance's own record (today's `ServerProfile` plus an assignment) | Almost no change to the instance side | Edits do not propagate: the reuse the user asks for becomes "apply again" on each instance; two sources of truth after the first edit |

### Invariants (for A + R)

1. **An instance always has exactly one instance profile** (user, 2026-11-26). Creating an instance
   takes one; the manager refuses to clear it. A record naming none or an unknown one, written by
   hand, cannot start (today's "names no profile").
2. An instance profile names exactly one server profile and zero or more model profiles. A start with
   none is refused, as today (`instance-no-model-profiles`, 409).
3. **Ports: two instances sharing a profile on one node.** The user's lead (2026-11-26): "the port
   could perhaps be auto-assigned". Today the address (`Hostname` and `Port`) is in the server profile,
   and an instance's server profile is exclusive on its node (`ServerProfileInUse`, `check_binding`;
   `client-address-in-use` is the client's text for the manager's `AddressInUse`, `client.rs` 142).
   What needs the port:
   - The router binds `--port` from the launch. Its children are its own business, behind it.
   - `wait-ready` (RS1) reads `--port` from the launch's argv, so it follows whatever the launch
     passes.
   - `save-slots` reads the port the same way.
   - Strata serves `:8580` and talks to instance `default` on `:8581`, and opencode's provider entry
     names the same port. Both are fixed in other programs' files, so **a client needs a port that
     stays the same across restarts**.
   - `check_binding` compares only the instances' own addresses. It cannot see a foreign listener
     such as Strata.

   | Option | Cost | Risk |
   | --- | --- | --- |
   | **P1. The address moves to the instance record**: `Hostname` and `Port` in the instance's section of `instances.ini`, out of the server profile. At create the manager proposes the lowest port from 8581 that no instance record holds and that nothing listens on at that moment; the administrator may change it. The record is the one truth | The migration moves `Hostname` and `Port` from each instance's server profile into its record; launch, `binding`, `check_address` and `AddressInUse` read the record; the server profile page loses two fields, and the instance page gains them; a new `SetInstanceAddress(As)` | A server profile no longer says where it listens, so the director picks the port per node at deploy (which it must do anyway). A foreign listener that starts later on the same port is still unseen, as today |
   | P2. Auto-pick only when the profile leaves `Port` unset, recorded in `instances.ini` at create | No page change for profiles that set a port | Two sources for the port (profile or record) and a rule for which wins; a profile with a port is still exclusive on its node, so sharing works only for some profiles |
   | P3. A free port picked at every start | Nothing recorded | Strata and opencode lose the instance at every restart. Rejected |

   **Decided: P1** (user, 2026-11-26). It makes the address what it is, a property of the instance on its node. It
   removes the exclusivity rule for profiles altogether: any number of instances on one node may
   share an instance profile or a server profile, and `AddressInUse` is judged on the records alone.
   It also gives the director the per-node port it needs. Migrated instance `default` keeps `:8581`,
   because the migration copies its server profile's `Port`, so Strata and opencode change nothing.
4. **A save of a profile that running instances use** (an instance profile's model list or server
   profile, a server profile, a model profile listed in one) takes effect only at each instance's next
   start (user, 2026-11-26: they must be restarted). The checks run on the render of every affected
   instance, and one failure refuses the whole save.

   | Option | Cost | Risk |
   | --- | --- | --- |
   | M. The manager restarts each running affected instance itself, as part of the save | No new page action | A save becomes a disruptive act that also needs `control`. It cuts in-flight requests and reloads models (minutes; RS's 10-minute limit can fail a start), on every instance at once. A partial failure leaves some restarted and some not, after a write that already landed |
   | **O. The answer lists the affected running instances; the page offers "Restart" for them, as 17d's restart offer does today** | The save answers `running: [ids]` instead of a bool; the page's offer calls the existing Restart per instance | An administrator who dismisses the offer runs the old settings until the next restart; the offer says so |

   **Decided: O** (user, 2026-11-26), the way every save works today. The administrator chooses when to cut the
   traffic, and the save stays a `configure` write with no service action. A "restart needed" mark that
   outlives the page is a later step, not part of this.
5. Deletable:
   - a **model profile** when no instance profile lists it (replacing "switched off and unassigned");
   - a **server profile** when no instance profile names it (today: no instance);
   - an **instance profile** when no instance names it;
   - an **instance** by today's rule, its instance profile kept for reuse.
6. The pool is one file, `models.ini`. `models.ini.disabled` and the switch go. A created model
   profile lands in `models.ini`, listed in no instance profile, so it renders nowhere. On macOS the
   configurator keeps its switch over its own per-user files, which have no instances.

### Migration and rollback

- **Upgrade from 2.99.0 files.** At the manager's start, before the renders, idempotent and
  render-preserving:
  1. Back up `instances.ini`, `assignments.ini`, `models.ini` and `models.ini.disabled` as
     `<name>.2.99.0`, once.
  2. For each instance without `InstanceProfile`, write an instance profile with the instance's own id
     (`default`). Its `ServerProfile` is the instance's, and its `Models` are the ids that instance's
     current render holds, computed from both pool files and its assignment. That covers `inherit`,
     `*` and `off` exactly.
  3. Write `InstanceProfile = <id>` into the instance's section and drop `ServerProfile`. With P1,
     also copy the server profile's `Hostname` and `Port` into the section (the effective values, so
     an unset `Port` becomes `9931`, `server_cfg::DEFAULT_PORT`), then drop them from the server
     profile.
  4. Append `models.ini.disabled`'s sections to `models.ini`, after the switched-on ones (the render
     order is the pool order, so the render keeps its order).
  5. Remove `assignments.ini` and `models.ini.disabled`.
  - The order keeps every crash point consistent: steps 2 and 3 resolve through the new profile with
    the same ids, and a twin left between 4 and 5 renders the first copy, which has the same bytes.
  - **Done when:** every `models@<id>.ini` is byte-identical before and after, every instance
    resolves the same `server@<s>.ini`, and every launch passes the same `--host` and `--port`.
- **The package pitfall.** llama.cpp's package and MSI copy a missing `assignments.ini` back at their
  next upgrade, because the migration removed it. So the manager must delete a stray
  `assignments.ini` once every instance names an instance profile, and llama.cpp's package must ship
  `instance-profiles.ini` (`[default] ServerProfile = default`, `Models =`) and the new
  `instances.ini` in place of `assignments.ini`. That package change needs a llama.cpp package build
  and install.
- **Downgrade.** A 2.99.0 manager would find no `ServerProfile`, so instance `default` would not
  start. It would also find no `assignments.ini`, so every render would hold `[*]` alone.
  - Recommended: the backups of step 1 plus one documented restore command. The `.deb` allows a
    downgrade; the framework's MSI refuses one.
  - Rejected: keeping `ServerProfile` and `assignments.ini` as mirrors, two sources of truth to keep
    in step.

### The director (step 14), not built

An instance profile is the unit the director deploys. "Profile P on node N as instance X" means:
- copy `server@<s>.ini`, the model sections P lists, P's section, and the model files (through the
  model store);
- then `CreateInstance(X, P)` on N.

Ids are unique per node only (8 random hex digits, checked on the node): the director qualifies them
by node (`node/id`) and never assumes they are global; it addresses a profile by the name it carries
when it copies one to another node. The single-node pool file of option A copies as sections; option
B would copy as files. Neither changes this flow.

### Decision (user, 2026-11-26)

A + R + P1 + O:
- **Storage and reference.** The pool file `instance-profiles.ini` in the engine's config folder, one
  section per instance profile with `ServerProfile = <s>` and `Models = a, b`. It is written only by
  manager methods under the `writing` lock. Each instance's section of `instances.ini` holds
  `InstanceProfile = <p>`, `Hostname` and `Port`, plus `Label` as today. `paths::instance_server_profile`
  resolves through the instance profile, and the render reads its `Models`.
- **What goes.** `assignments.ini`, `models.ini.disabled`, the switch, the 17d and 17e methods and
  routes, and the `Hostname` and `Port` keys of a server profile.
- **The migration** follows "Migration and rollback", with backups and a documented restore.
- **The restart** is offered by the page.

Briefs for the designer:
- **16** (17d and 17d2): the instance page's server profile switch becomes the instance profile picker
  and the address fields; 17d2 is withdrawn.
- **22**: the Models list without switches, and the model profile page without its switch.
- **New, 23**: the instance profile list and page (+ and minus over the model profiles, the server
  profile picker, delete), and the restart offer listing every affected running instance.

### Slices (smallest first; Windows type-checked only)

1. **IP1** (`pai-core`, pure, no I/O): `instance_profiles` parse and section edit; `assign::render`
   from an id list; `migrate_model(old texts) -> new texts` (the instance profile per instance, the
   merged pool, the address moved into the record, `assignments.ini` and `.disabled` gone).
   Done when: for fixtures covering `inherit`, `on`, `off`, `* = inherit`, `* = on`, a switched-off
   profile and an unset `Port`, every old render equals the new one byte for byte; the address is the
   effective one (unset `Port` is 9931); a second run changes nothing; a crash-point fixture (profile
   written, record not) completes to the same result.
2. **IP2** (`pai-manager`): the migration at start, before the renders: the `<name>.2.99.0` backups
   once, then writes in the record's crash-safe order, and a stray `assignments.ini` deleted once every
   instance names a profile. Launch, `binding`, `check_address` and GT5's `instance_devices` resolve
   through the record and the instance profile. `WriteFile` of `assignments.ini` and
   `models.ini.disabled` is refused with a key. Done when: the manager tests' fixture install starts
   with identical renders and launch argv (`--host`, `--port`, `--models-preset`); the backups exist
   once; a re-created `assignments.ini` is removed at the next start. **Real-machine check** after the
   deploy and the user's restart of `llama.cpp@default`: `/etc/llama.cpp` migrated, the backups there,
   `default` up on `:8581`, Strata still served.
3. **IP3** (`pai-manager`, `pai-core` client): methods, each with its `As` form, `configure`, one
   action record:
   - `ListInstanceProfiles`, `CreateInstanceProfile(p, server)`, `DeleteInstanceProfile(p)`
     (refused while an instance names it), `SetInstanceProfileServer(p, s)`,
     `AddInstanceProfileModel(p, m)`, `RemoveInstanceProfileModel(p, m)`;
   - `SetInstanceProfile(instance, p)` and `SetInstanceAddress(instance, host, port)`;
   - `CreateInstance(id, p)` with the proposed free port from 8581 (no record holds it, a bind
     test passes).
   - The delete rules change: a model profile when no instance profile lists it, a server profile when
     no instance profile names it.
   - `CreateModelProfile` writes into `models.ini`; the 17d and 17e methods are removed.
   - Every save answers the running instances it affects.
   Done when: each method's success, refusal keys and render effect are tested over D-Bus and the
   pipe; a save failing one affected instance's check writes nothing; two instances sharing one
   profile on different ports both render.
4. **IP4** (`pai-bff`, `fe/briefs/api-contract.md`): `GET|POST /api/profiles/instance`,
   `GET|DELETE /api/profiles/instance/{p}`, `PUT .../{p}/server`, `PUT|DELETE .../{p}/models/{m}`,
   `PUT /api/instances/{id}/profile`, `PUT /api/instances/{id}/address`, `POST /api/instances` taking
   `instanceProfile`. The switch route, `enabled`, the 17d and 17e routes and the server profile's
   `Hostname` and `Port` fields are dropped. The saves answer `running: [ids]`. Done when: each route's
   200 and refusal map are pinned in the bff tests; the removed routes answer 404; the contract matches.
5. **IP5** (`fe`, brief 22): the plain Models list and the model profile page without its switch.
   Done when: the brief's tests are green and the designer's UX check passes.
6. **IP6** (`fe`, briefs 23 and 16): the instance profile list and page, the instance page's picker
   and address, and the restart offer. Done when: the briefs' tests are green and the designer's UX
   check passes.
7. **IP7** (`pai-cli`, `pai-app`; superseded by the amendment's IP7): `pai instance-profile list|show|create|delete|server|
   add|remove` and `pai instance profile|address`; under the manager, `pai model-profile
   enable|disable` and the Models tab's switch are gone (macOS keeps them on its own files); the
   import of `presets.ini.disabled` appends to `models.ini`; the Server tab shows the address from the
   instance. Done when: the CLI and app tests pin each command and the import; the GUI's switch is
   absent under the manager and present on macOS.
8. **IP8** (`xtask`, llama.cpp's `.deb`, `.rpm` and MSI): ship `instance-profiles.ini` (`[default]
   ServerProfile = default`, `Models =`) and the new `instances.ini` (`InstanceProfile = default`,
   `Hostname`, `Port`); stop shipping `assignments.ini`; the server profile default without
   `Hostname` and `Port`. Done when: the package tests pin the files and the absence; the MSI text
   checks pass. **Needs a llama.cpp package build and install** (beyond the framework-only deploy) and
   then the user's restart.
9. **IP9** (docs agent): `AGENTS.md`'s file list, `crates/bff/README.md`, the packaging guide and the
   restore command for a downgrade.

### Amendment: placement and memory per model inside the instance profile (user, 2026-11-26): accepted (user, 2026-11-26)

The user's extension (relayed 2026-11-26): layer distribution, split type and tensor assignment are set
per model inside the instance profile, because an instance profile depends on the hardware it runs on.
They leave the model profiles, which become hardware-independent. IP1 was stopped before it built
anything, so the slices above are revised here once this is accepted.

**The decisions (user, 2026-11-26).** K2: the memory-sized keys move with placement. Unassigned
models' placement goes to a migration-made instance profile `unassigned`. `pai-config` hides its
placement controls under the manager, with a pointer to the web UI (macOS keeps them); superseded the
same day by the GUI's removal. The relaxed
migration check is accepted: the same keys and values per model, in the same section order.

**The key split** (every key of `checks::WEB_MODEL_PROFILE_KEYS` and `MODEL_PROFILE_KEYS_NOT_ON_WEB`,
2026-11-26). A key moves when it says where the weights go or is sized by the memory of the hardware.
- **Moves to the entry `[<p>/<m>]`:**
  - placement: `device`, `split-mode`, `tensor-split`, `main-gpu`, `override-tensor`, `n-gpu-layers`,
    `n-cpu-moe`, `n-cpu-ffn`, `moe-cache-mib`, `op-offload`, `repack`, `no-host`, `lazy-mode`,
    `load-mode`, `fit`, `fit-ctx`, `fit-target`, `device-draft`, `n-gpu-layers-draft`,
    `mmproj-device`, `mmproj-offload`;
  - memory-sized: `ctx-size`, `parallel`, `kv-unified`, `kv-unified-per-slot`, `batch-size`,
    `ubatch-size`, `cache-type-k`, `cache-type-v`, `flash-attn`, `cache-ram`, `ctx-checkpoints`,
    `checkpoint-min-step`, `spec-draft-n-ubatch`, `spec-draft-type-k`, `spec-draft-type-v`;
  - `load-on-startup`: which models an instance preloads is a decision of that deployment, judged
    against its server profile's `ModelsMax` (`load-on-startup-over-max`). This one is my call, not
    stated by the user; it follows their rule (the model profile keeps the file, sampling and
    behaviour).
- **Stays in the model profile:**
  - the file and the assets: `model`, `hf-repo`, `hf-file`, `mmproj`, `model-draft`;
  - sampling: `temp`, `top-k`, `top-p`, `min-p`, `repeat-penalty`, `presence-penalty`,
    `backend-sampling`, `n-predict`;
  - behaviour:
    - chat and reasoning: `jinja`, `chat-template-kwargs`, `prefill-assistant`, `reasoning`,
      `reasoning-format`, `reasoning-effort`, `reasoning-preserve`, `reasoning-budget`,
      `reasoning-budget-message`;
    - embeddings: `embeddings`, `pooling`;
    - caching: `cache-reuse` (a reuse chunk, not a size);
    - vision: `image-min-tokens`, `image-max-tokens` (they size the vision buffer too, but they
      set what the model sees: kept as behaviour);
    - speculation: `spec-type`, `spec-draft-n-max`, `spec-draft-n-min`, `spec-draft-p-min` and
      every `spec-ngram-*` key.
- A key added to the lists later is classed in the same commit as its control (`checks.rs` gains the
  two lists, `PLACEMENT_KEYS` and the rest, and a test that their union is the whole key set).

**File shape.** Options:
- **S1 (decided): sections in `instance-profiles.ini`**, `[<p>]` with `ServerProfile`, and one
  `[<p>/<m>]` section per model entry holding that model's P keys. The id rules of both kinds exclude
  `/`, so the name cannot be misread. Membership is the presence of the entry section, empty when the
  model has no placement. The `Models` key of the accepted design goes, because the sections are the
  list, in their order, and one truth is better than two. + adds an empty `[<p>/<m>]`; minus removes
  it. The director copies `[<p>]` and every `[<p>/*]` together, one file, adjacent sections.
- S2: a second pool, `placements.ini`. Two files to keep in step on every create, delete and copy, for
  nothing S1 lacks. Rejected.
- S3: inline lists in `[<p>]`. Unreadable and unparseable by the INI reader. Rejected.

**The render.** For each entry `[<p>/<m>]`, the section of `models@<id>.ini` is the model profile's
section from `models.ini` (bytes kept) followed by the entry's key lines. The model profile no longer
holds a P key: after the migration the manager refuses a `models.ini` write carrying one
(`model-profile-placement-key [key]`), so no precedence rule is needed. GT5's ROCm `load-mode` default
stays a render rule for an entry that leaves it unset.
- **Byte identity cannot hold.** Moving keys out and appending them changes the key order inside a
  section, and a comment line above a moved key stays behind in `models.ini`. The relaxed check below
  is accepted (user, 2026-11-26).
- llama-server reads a section as a set of keys (`tools/server/README.md`, presets; a duplicate key is
  what order would change, and the refusal above excludes it). So the migration's done-when becomes:
  every rendered section parses to the same key and value set as before (`ini::parse_sections`), and
  the sections come in the same order.

**The migration** extends IP1's function:
1. For each migrated instance profile (one per instance, `default` today) and each model its render
   holds, move that model's P keys from its `models.ini` section into `[<p>/<m>]`.
2. A model held by two instances' renders gets the keys in both entries (copies).
3. A model that no render holds has placement keys that fit no instance profile. Options:
   - (a) drop them, kept only in the `models.ini.2.99.0` backup and named in the journal;
   - **(b, decided)** collect them in a migration-made instance profile `unassigned`
     (`ServerProfile = default`, the only server profile they could have been set against), one entry
     per such model. It is visible, deletable when no instance names it, and keeps tuned but
     switched-off presets usable by copying the entry;
   - (c) keep them in `models.ini`, which breaks the placement-key refusal. Rejected.
   `unassigned` is created only when such a model exists.
4. P keys then leave every `models.ini` section.

**The checks.**
- The device-bound check (`model-profile-device-outside`) becomes local: an entry's device keys
  against its own profile's server profile `Devices`, in the same file. A server switch of the profile
  re-checks every entry.
- The memory check (`check_profile_memory`) keeps judging renders. It now reads the entry's
  placement with the model profile's size and V keys.
- The `n-cpu-moe` range and the tensor-rule checks (`checks.rs`) move with their keys to the entry
  write.
- The model-info read stays on the model profile (it is the model file's facts), so the entry page
  reads `GET /api/profiles/model/{m}/model-info` as the model page does today.

**What changes beyond the accepted slices.**
- **Manager:** `SetInstanceProfileModel(p, m, values, revision)` for an entry's P keys, with its `As`
  form and the checks above. `AddInstanceProfileModel` adds an empty entry. `CreateModelProfile` with
  `from` copies B and V keys only.
- **bff:** `GET|PUT /api/profiles/instance/{p}/models/{m}` (the P keys and a revision). `PUT
  /api/profiles/model/{id}` refuses a P key with 422 and `field`.
- **Web UI:**
  - The model profile page loses the GPU distribution, Tensor placement and Hardware cards and the
    vision placement keys (briefs 02e and 22).
  - A per-model entry page under the instance profile, `#/profiles/instance/<p>/models/<m>`, takes
    those cards (briefs 14 GPU distribution, 19 layer sliders and 21 tensor placement move there).
  - The new instance profile brief is **26**, since 23 is "collapsible cards".
- **`pai-config` and `pai`** (superseded 2026-11-26: `pai-config` is removed in 2.99.1, so nothing is
  hidden or kept on macOS; "Removing pai-config"): under the manager, the Models tab's placement controls (the GPU split
  table) leave the model profile. Recommended: hidden there, with a hint that placement is set on the
  instance profile in the web UI (or `pai instance-profile placement <p> <m> key=value`). macOS keeps
  them on its own `models.ini`, which has no instances. Decided (user, 2026-11-26): hidden, with the
  pointer.
- **Benchmark sweeps.** `pai-app` `bench/sweep.rs` writes the swept key into `models.ini`. A sweep of a
  P key (`tensor-split`, `n-cpu-moe`, `override-tensor`) must write the instance profile's entry
  instead, through the manager, and put it back. The `optimize-preset` skill then tunes an entry, not
  a model profile section.

**Slices** (these replace IP1 to IP9 above; smallest first; Windows type-checked only):
1. **IP1** (`pai-core`, pure):
   - `instance_profiles` with the `[<p>]` and `[<p>/<m>]` shape;
   - `PLACEMENT_KEYS` and the stay list, their union tested to be the whole key set;
   - the render: the model section followed by the entry;
   - the migration function: the instance profile per instance, the moved keys per held model,
     copies for a model held twice, `unassigned` for the rest, the merged pool, the address moved
     into the record.
   Done when: each rendered section parses to the same key and value set as before, in the same
   section order; a second run changes nothing; a crash-point fixture completes.
2. **IP2** (`pai-manager`):
   - the migration at start, with the backups and the stray `assignments.ini` rule;
   - the resolution through the record (launch, binding, GT5);
   - `WriteFile` of `assignments.ini` and `.disabled` refused, and a `models.ini` write carrying a
     moved key refused (`model-profile-placement-key [key]`).
   Done when: the fixture install starts with equal renders and launch argv. **Real-machine check**
   after the deploy and the user's restart: `default` up on `:8581`, Strata served, the backups and
   `unassigned` present.
3. **IP3** (`pai-manager`, client):
   - the instance profile methods; `SetInstanceProfileModel(p, m, values, revision)` with the moved
     keys' checks (ranges, tensor rules, the local device check against the profile's `Devices`,
     memory on every affected render); `SetInstanceProfile`, `SetInstanceAddress`;
   - `CreateInstance` with a free port from 8581; the delete rules; `CreateModelProfile` into
     `models.ini`, copying the stay keys only; saves answer the affected running instances.
   Done when: each method's success, refusals and render effect are tested over D-Bus and the pipe.
4. **IP4** (`pai-bff`, `pai-core` client, the manager's transports). The route contract, settled
   2026-11-28 (architect; the user asleep, the coordinator taking the recommended options) from
   brief 26 section 0, the IP3 methods as built and the IP4 follow-ups of `PLAN.md` step 10. It is
   the source `fe/briefs/api-contract.md` copies.

   **Rules every route keeps.**
   - Behind the session, as today: 401 `session-required`, 403 `session-not-administrator`, the
     manager's `As` refusal ending the session; 503 `client-unavailable` before the call was handed
     over, 504 `client-timeout` after.
   - **Wire keys are brief 26's.** The bff maps the manager's names to them, one small table:
     `instance-profile-bad-id` to 422 `invalid-instance-profile-id` (field `id`),
     `InstanceProfileExists` to 409 `instance-profile-name-taken` (field `id`), `NoInstanceProfile`
     to 404 (on a path) or 422 (in a body) `no-instance-profile-named`, `NoServerProfile` to 422
     `no-server-profile-named` (field `server`), `InstanceProfileInUse` to 409
     `instance-profile-in-use [instance]`. Every other keyed refusal keeps the manager's key and args
     (422 for a value rule, 409 for a conflict), as `server_profiles.rs` does. Why: IP6a already
     tests these names, and one table in the bff is cheaper than renaming strings in the web UI.
   - **Every write that re-renders answers `{running: [<instance id>…], notConverged: [{instance,
     key, args}…]}`**, decoded from the manager's `Affected` (bus `a{sv}`, the pipe's object).
     `running` is a list on every such route, the model and server profile saves included (they
     answer `running: bool` today: their web UI readers change in the same slice, and a reader must
     test `running.length`, an empty array being truthy in JavaScript).
   - Revisions: only the entry save carries one on the wire, a SHA-256 hex of the profile's own
     sections (`[<p>]` and its `[<p>/*]`); the bff reads the pool, compares the hash, and hands the
     pool text it read to the manager, which compares it under `writing` (409 `stale-revision`).
     Every other instance profile and instance write acts at once with no revision; the bff passes
     the manager the text it has just read (`GetInstanceProfile`'s revision, `instances.ini` by
     `ReadFileAs`), so the manager's compare guards only its own read-to-write window. This
     withdraws the revision the earlier IP4 list gave `PUT .../profile` and `.../address`: each is
     one control on the instance page, and last writer wins on one value.

   **Instance profiles** (new routes; IP6a's three keep their shapes).
   - `GET /api/profiles/instance`: `{rows: [{id, server, models: [<model id>…], usedBy: [<instance
     id>…]}]}`, pool order. `usedBy` is computed by the bff from the instance rows' `instanceProfile`.
   - `POST /api/profiles/instance` `{id, server}`: 201 `{id}`; 422 `invalid-instance-profile-id`,
     409 `instance-profile-name-taken`, 422 `no-server-profile-named`.
   - `GET /api/profiles/instance/{p}`: `{id, server, models: [{id, keys: <count>}], usedBy,
     revision}`; 404 `no-instance-profile-named`. The counts and the hash come from the pool text
     `GetInstanceProfile` answers, parsed by the bff with `pai-core`'s INI reader: no new method.
   - `DELETE /api/profiles/instance/{p}`: 204; 409 `instance-profile-in-use [instance]`, 404.
   - `PUT /api/profiles/instance/{p}/server` `{server}` (`SetInstanceProfileServer`): the affected
     answer; 404, 422 `no-server-profile-named`. A card the switch takes away is no refusal: the
     instances it no longer fits are in `notConverged` ("Convergence").
   - **The proposal is settled: `POST /api/profiles/instance/{p}/models` `{model}` adds an entry**
     (`AddInstanceProfileModel`): 201 with the affected answer; 404, 422 `no-model-profile-named`
     (field `model`), 409 `instance-profile-model-listed`. **`PUT .../models/{m}` `{values, revision}`
     only saves an entry** (`SetInstanceProfileModel`): 200 `{revision, running, notConverged}`, the
     new hash so a second save needs no re-read; 404 `no-instance-profile-model`, 422
     `model-profile-stay-key [key]` and the value rules (`not-whole-number-in-range`,
     `tensor-split-format`, `override-no-device`, the enums), 409 `stale-revision`, 422
     `model-profiles-malformed` with no revision. Why the split: a create and a replace are
     different acts with different refusals, and a PUT that creates would need a revision the add
     does not.
   - `DELETE .../models/{m}` (`RemoveInstanceProfileModel`): the affected answer; 404
     `no-instance-profile-model`.
   - `GET .../models/{m}`: `{profile, server, model, values: {<key>: <value>…}, revision}`, the
     entry's keys in file order, from the same pool text; 404 as above.

   **Instances.**
   - `GET /api/instances` rows gain `instanceProfile`, `hostname` (null when the record sets none),
     `converged`, `reason` (`{key, args}` or null) and `pendingRestart`, the last three from
     `InstanceStates()`.
   - `PUT /api/instances/{id}/profile` `{instanceProfile}` (`SetInstanceProfile`): the affected
     answer; 404 for the instance, 422 `no-instance-profile-named`, 409 `address-in-use [instance]`.
   - `PUT /api/instances/{id}/address` `{hostname, port}` (`SetInstanceAddress`; `hostname` null
     clears it): the affected answer; 422 `invalid-port`, 422 `invalid-hostname`, 409
     `address-in-use [instance]` (the manager's names; the bff maps any that differ).
   - `POST /api/instances` `{engine, id, instanceProfile}`: 201 `{id, port}`, the port the manager
     proposed from 8581; 409 `instance-exists`, 422 `no-instance-profile-named`, 503 `no-free-port`.
     `CreateInstance` takes the instance profile instead of the server profile and answers the port.

   **Model profiles.**
   - `GET /api/profiles/model` rows and `GET /api/profiles/model/{id}` gain `usedBy`, the instance
     profiles that list the model, pool order, computed by the bff from `InstanceProfiles`.
   - `DELETE /api/profiles/model/{id}`: 204; 409 `model-profile-assigned [profile, "<a>, <b>"]`
     naming the instance profiles (the manager's key, kept: the earlier `model-profile-in-use` name
     here is withdrawn); **409 `model-profile-enabled` is dropped** with its mapping and its doc.
   - `PUT /api/profiles/model/{id}`: a moved key is 422 `model-profile-placement-key [key]`, field.

   **Removed (404).** `PUT /api/profiles/model/{id}/enabled`, `PUT /api/instances/{id}/profiles/server`,
   `GET|PUT /api/instances/{id}/profiles/model` and `PUT .../profiles/model/{profile}`, with the
   manager's `SetModelProfile(As)` and `SetServerProfile(As)` on both transports and in the client,
   and every write of `assignments.ini` left in `CreateInstance` and `RemoveInstance`. The checks'
   `model-profile-enabled` key and string go with them. `GET|PUT /api/instances/{id}/server` stays
   (brief 26 section 7 owns its fate).

   **Transport changes the contract needs** (what exists, checked 2026-11-28: the client's instance
   profile writes answer `()`, `SetInstanceProfileServer` exists only in `service.rs`, the bus
   `Instances` row has no instance profile or host, `CreateInstance` takes a server profile, and
   `SetInstanceProfileModel` takes an `instance` argument it only checks for existence).
   - `pai-core` client: an `Affected {running, not_converged}` type; every re-rendering write
     returns it (`write_file_if`, the entry add, remove and save, the server switch,
     `set_instance_profile`, `set_instance_address`, the model profile delete).
   - `SetInstanceProfileServer(As)` exported on the bus and the pipe, answering `Affected`.
   - `SetInstanceProfileModel` loses its `instance` argument (`(s profile, s model, a(ss) values, s
     revision)`): the entry belongs to the profile, and the entry page names no instance.
   - The instance row (bus `Instances`, pipe `ListInstances`) gains `instanceProfile` and
     `hostname`, appended to the row; the protocol number in `Version()` goes up. No fallback for
     an older row: no manager past IP2 is deployed, and the manager, bff and `pai` ship at one
     version in the framework's packages, so the one migrating deploy installs them together. The
     states stay in `InstanceStates()`.
   - `CreateInstance(engine, id, instanceProfile)` answering the port.

   **Slices**, each one tester and coder round, in order:
   - **IP4a** (`pai-core` client, manager transports): `Affected` on every re-rendering write;
     `SetInstanceProfileServer(As)` exported; `SetInstanceProfileModel` without `instance`; the
     client's `set_instance_profile_model` and `set_instance_profile_server`. Done when: over D-Bus
     and the pipe, each write's `running` and `notConverged` rows decode in the client (one save that
     leaves an instance over its memory), and the two new client methods round trip with their
     refusal keys.
   - **IP4b** (manager, client): the instance row's `instanceProfile` and `hostname`, the protocol
     bump; `CreateInstance` by instance profile answering the port. Done when: both transports' rows
     carry both fields and the states; a create answers `8581` on an empty record and `8582` with
     8581 taken; `Version()` answers the new protocol number.
   - **IP4c** (bff): the instance profile routes above with the key table and the hash revision.
     Done when: every route's answer and refusal is pinned; a stale hash is 409; an edit of another
     profile leaves the hash unchanged; `usedBy` is pinned.
   - **IP4d** (bff): the instance routes (rows, profile, address, create). Done when: each answer
     and refusal is pinned, the rows' three states included.
   - **IP4e** (bff, and the two web UI readers): `usedBy` on both model profile reads, the dropped
     409, the moved-key 422, and the model and server profile saves answering the list shape. Done
     when: pinned in the bff tests, and the web UI's restart offer tests pass with `running: []`.
   - **IP4f** (manager, client, bff): the removals. Done when: the four routes answer 404, the two
     verbs are unknown methods on both transports, and no production code names `assignments.ini`
     except the migration and its refusal of a write.
   - **Watch in IP4d to IP4f** (architect, 2026-11-28):
     - IP4d: a body still carrying `serverProfile` is refused (400 `instances-malformed` or the
       route's malformed key), never read as an instance profile; the address's `hostname: null`
       clears the key, an absent one keeps it; the revisions are the pool text for the profile
       switch and `instances.ini` for the address, read just before the call (IP4a's shape).
     - IP4e: `usedBy` matches model ids **case-insensitively**, as the manager's
       `model-profile-assigned` does, or a row shows a live minus the delete then refuses; the web
       UI's readers of the two saves test `running.length`.
     - IP4f: `create_instance` and `remove_instance` stop touching `assignments.ini`, but the
       migration's read, its backup and the refusal of a `WriteFile` of it stay; xtask's shipped
       `assignments.ini` is IP8's, not IP4f's.

5. **IP5** (`fe`, briefs 22 and 02e): the plain Models list; the model profile page without the
   switch and without the moved keys' cards and fields. Done when: the brief's tests are green and
   the designer's UX check passes.
6. **IP6** (`fe`, new brief 26 and brief 16, with 14, 19 and 21 moved): the instance profile list and
   page, the per-model entry page with the placement and memory cards, the instance page's picker,
   address and restart offer. Done when: the briefs' tests are green and the UX check passes.
7. **IP7** (`pai-cli`, `pai-app`; the GUI part dropped, user 2026-11-26: `pai-config` is removed in
   2.99.1, "Removing pai-config"). Designed 2026-11-28 (architect; the coordinator taking the
   recommended options overnight).

   **What exists (checked 2026-11-28).** `pai` has `server show|set|boot`, `model-profile
   list|show|delete|enable|disable|download`, `control`, `bench` and `config import`, all for the one
   instance `default` (`server_control::INSTANCE`). The server file is found through `Instances()`'s
   `server_profile` (`ManagerBackend::manager_name`, `crates/app/src/server_control.rs`), which
   already resolves through the instance profile (`paths::instance_server_profile`).
   - **The download bug** (`PLAN.md` step 10). `server_cfg::load` swallows every read error into the
     defaults (`.ok().flatten()`, `crates/app/src/server_cfg.rs:15`), so `server_cfg::models_dir()`
     answers the instance default `/var/lib/llama.cpp/models` whenever the manager's read fails.
     Reading an instance file needs `control` (`Manager::read_file`), which polkit gives without a
     password only in the active session. Most likely cause (unverified, not reproduced): `pai` run
     from a shell outside the active session (SSH, a terminal multiplexer), its read refused,
     `ModelsDir = /mnt/data/llama.cpp` never seen.
   - **The download also writes moved keys.** `hf::model_profile_from_download` fills the fit's
     placement into the model profile and `model_profiles::save` writes it into `models.ini`, which
     the manager now refuses (`model-profile-placement-key`).
   - **The sweep too.** `bench::sweep::set_key` saves a swept key into the model profile
     (`sweep.rs:1119`, `:1199`); a moved key is refused the same way.

   **Commands and their manager methods.** `pai` runs as the user and calls the plain methods
   (never the `As` forms, which only the bff's account may call), guarded by polkit as today:
   `configure` (a `pai` member, with their password, kept a while) for every write and for the
   instance profile reads, which the manager guards as `configure` too.
   - `pai instance-profile list` (`InstanceProfiles`); `show <p>` (`GetInstanceProfile`, printing
     the `[<p>]` and `[<p>/*]` sections as INI); `create <p> --server <s>` (`CreateInstanceProfile`);
     `delete <p>` (`DeleteInstanceProfile`); `server <p> <s>` (`SetInstanceProfileServer`);
     `add <p> <m>` and `remove <p> <m>` (`Add|RemoveInstanceProfileModel`).
   - `pai instance-profile placement <p> <m> key=value… [key=]`: reads the entry from
     `GetInstanceProfile`'s pool text, applies the changes (`key=` removes a key) and sends the whole
     entry with that text as the revision (`SetInstanceProfileModel`); a `stale-revision` is
     reported, never retried silently.
   - `pai instance list` (`Instances` with `InstanceStates`: id, label, instance profile, address,
     not converged with its reason, pending restart); `pai instance profile <id> <p>`
     (`SetInstanceProfile`); `pai instance address <id> [--host <h> | --clear-host] [--port <n>]`
     (`SetInstanceAddress`). The revision each needs is the text `pai` has just read, as the bff does.
   - Every write that re-renders prints its `running` instances (with the restart command) and its
     `notConverged` rows with their reasons, in `cli.toml`'s strings.
   - **Retired under the manager:** `model-profile enable|disable` (nothing to switch: the manager
     refuses `models.ini.disabled`), `server set --host|--port` (the address is the instance's:
     `pai instance address`), and the `server show` lines for them, which read the record instead.
     macOS keeps the per-user files and every one of these as today; the new commands answer there
     that they need the manager.
   - `--instance` on `server` and `control` waits: it changes nothing 2.99.1 needs, and UL's
     generated ids (2.99.2) change what an id looks like.

   **Slices**, in order, each one tester and coder round:
   - **IP7a** (`pai-app`, `pai-cli`): **the download bug.** Under the manager the server profile is
     read through the instance's record and a failed read is an error, never the defaults:
     `model-profile download` and `delete --delete-files` stop with the manager's refusal and write
     nothing. Done when: with a fake manager whose instance's server profile sets `ModelsDir = /x`,
     the download's target is `/x`; with that read refused, the command exits non-zero naming the
     refusal and nothing is written under the instance default; an unset `ModelsDir` still answers
     the instance default.
   - **IP7c** (`pai-app`, `pai-cli`): **the download writes the stay keys only**, through
     `CreateModelProfile`'s rules; `--instance-profile <p>` also adds the entry and saves the fit's
     placement into it (`AddInstanceProfileModel`, `SetInstanceProfileModel`); without it the
     placement line is printed as advice. Done when: no `models.ini` write carries a moved key; with
     the option the entry holds the fit's keys; a refusal of the entry leaves the model profile
     created and says so.
   - **IP7d** (`pai-cli`): `pai instance-profile` with its seven verbs. Done when: each verb's
     success, its refusal keys and its printed `running` and `notConverged` are pinned against a
     fake manager.
   - **IP7e** (`pai-cli`): `pai instance list|profile|address`; `server set --host|--port` and their
     `server show` lines retired under the manager. Done when: pinned as IP7d; `server set --port`
     under the manager is a usage error naming `pai instance address`.
   - **IP7f** (`pai-app`, `pai-cli`): `model-profile enable|disable` and the list's switched-off
     mark retired under the manager; `pai config import` appends a user's `presets.ini.disabled` to
     `models.ini` (moved keys stripped into the `unassigned` entry, as the migration does) and never
     writes `models.ini.disabled`. Done when: the import test shows the appended sections and no
     write of the disabled file; macOS's tests of enable and disable still pass. **Completion
     marker** (architect, 2026-11-29): `settings.ini` `ImportedDisabled = <sha256 of presets.ini
     followed by presets.ini.disabled>` (both files, so a user with only `presets.ini` is not
     counted as marked; an edit of either re-offers), written only after the pool and every entry
     landed, and kept by `settings.ini`'s save. The import is offered while it differs. On a
     re-offered run a listed entry that already holds keys is left alone and a listed empty one (add
     landed, set refused) gets its keys, so edits survive and a half-done run recovers;
     `ini::replace_key` refuses any read error but NotFound (chosen over re-offering on a missing
     entry, which overwrites edits, and a manager verb, which is more than a one-time import needs).
8. **IP7b** (`pai-app` bench, after IP7c): a sweep of a moved key writes and restores the entry
   `[<p>/<m>]` of the instance profile `default` runs (read from `Instances`), through
   `SetInstanceProfileModel`; a stay key goes to the model profile as today. The pending file
   `bench\sweep-pending-<stamp>.json` records which file and entry hold the original. Done when: the
   sweep tests pin both paths and the restore after an interrupt; `models.ini` is untouched by a
   moved key's sweep. **Real-machine check**: one short sweep on the GPUs with the user's go-ahead.
9. **IP8** (`xtask`, llama.cpp's `.deb`, `.rpm` and MSI): the defaults of the new shape.
   - **Ships** (`/usr/share/private-ai/llama.cpp/`, `crates/core/defaults/` and `windows/`):
     `server@default.ini` without `Hostname` and `Port`; `models.ini` as today (no sections);
     `instances.ini` as `[default] InstanceProfile = default`, `Hostname = localhost`,
     `Port = 9931` (the address today's default server profile gives, so a fresh install answers
     where it did); `instance-profiles.ini` as `[default] ServerProfile = default`, no entries.
     **No `assignments.ini`.**
   - **The pair rule (a data-loss trap found 2026-11-28).** The postinst (and the MSI) copies
     `instances.ini` and `instance-profiles.ini` **only together, only when `instances.ini` is
     missing** (a fresh install). Copying `instance-profiles.ini` alone onto a tree not yet migrated
     would hand the migration a written `[default]` with no entries; `migrate_model` keeps a profile
     already written (`profile_is_written`, `crates/core/src/migrate_model.rs:176`) while it strips
     the moved keys from `models.ini`, so `default`'s placement keys would be lost.
     `server@default.ini` and `models.ini` keep their copy-when-missing.
   - **The MSI repair (CI run 46247199213, decided 2026-11-29).** A component's condition is judged
     only at its first install; a repair reinstalls an installed component whose key file is
     missing, so `msiexec /f` restores a deleted `instance-profiles.ini` beside a standing record.
     `msidbComponentAttributesTransitive` is rejected: on a reinstall whose condition turned False
     it *removes* the component, which would delete the live pool on every repair after the first
     install, and `Permanent` is documented only for uninstall (Component table, Attributes and
     Condition, https://learn.microsoft.com/en-us/windows/win32/msi/component-table; "Using
     Transitive Components", https://learn.microsoft.com/en-us/windows/win32/msi/using-transitive-components).
     **Accepted instead:** the repair restoring a deleted pool, on a tree this MSI installed fresh,
     brings back `[default] ServerProfile = default` beside a migrated record, which is harmless.
     **The trap is closed in the migration, on every OS:** `migrate_model` recomputes a written
     profile that has **no entries** when the record section of the same id still has no
     `InstanceProfile` (a shipped default landing on an unmigrated tree, say after the restore
     command), and keeps every other written profile as today. A crash-recovery profile with
     entries is kept; one with none means the render held no model, so recomputing gives the same.
     The tester pins: the CI repair step expects the restored pool's default bytes and
     `instances.ini` unchanged; `migrate_model` units for an unmigrated record plus an empty
     shipped `[default]` (the entries carry the moved keys, nothing lost) and for a crash-recovery
     profile with entries (kept byte for byte).
   - Done when: the package tests list the four files and no `assignments.ini`; the postinst text
     copies the pair under one `instances.ini` test; a fresh-install test tree starts with a render
     equal to today's fresh install, at `localhost:9931`; the Windows CI install test checks the
     same four files.
   **The migrating deploy on this machine** (the coordinator runs it, user go-ahead 2026-11-28):
   1. Before: note `sha256sum /etc/llama.cpp/models@*.ini`, the address and `--models-preset` in
      `ps -o args= -C llama-server`, `ls /etc/llama.cpp`, and that Strata answers on `:8580`.
   2. The framework deploy (standing go-ahead): `xtask build framework`, `xtask package framework`,
      `xtask install` with the framework's four `.deb`s. The manager restarts and migrates at its
      start; the instances keep running the old pair.
   3. Check: `/etc/llama.cpp/<name>.2.99.0` for each of `instances.ini`, `assignments.ini`,
      `models.ini`, `models.ini.disabled` that existed; `instance-profiles.ini` with one profile per
      instance and `unassigned` when a model was in no render; no `assignments.ini` or
      `models.ini.disabled`; every `models@<id>.ini` hash equal to step 1; a `launch@<id>.ini` per
      instance; `pai instance list` showing each running instance pending restart (no `applied`
      yet) and converged. A failure here: stop, restore (below), report.
   4. IP8's llama.cpp packages: `xtask build llama`, `xtask package llama`, install them. Its prerm
      stops the running instances and its postinst starts them again: **this is the one restart**,
      and it also clears the pending restart. Nothing is copied (`instances.ini` exists).
   5. Check: each instance `active`, `curl -fsS http://<host>:<port>/health` 200 on the address in
      its `instances.ini` section (`default` on `:8581` here), the same `--models-preset` file and
      address as step 1, `pai instance list` converged with no pending restart, still no
      `assignments.ini`, Strata answering on `:8580`.
   - **Restore** (IP9 documents it): stop the instances, copy each `<name>.2.99.0` back over
     `<name>`, remove `instance-profiles.ini` and every `launch@<id>.ini`, install the previous
     framework `.deb`s (the `.deb` allows a downgrade), start the instances.
10. **IP9** (docs agent): `AGENTS.md` (the files under the manager, `pai` commands),
    `crates/bff/README.md`, the packaging guide (the shipped pair and the pair rule), the deploy
    steps and the restore command above, and the `optimize-preset` skill (it tunes an entry now).
11. **CP** (user, 2026-11-27; brief 26 section 12): create a server or instance profile as a copy.
    - **Options.** (a) The bff reads the source and creates the copy: two calls, not atomic, and a
      server profile's `OpencodeApiKey` passes through the bff. (b) Manager verbs that copy under
      the `writing` lock. **Recommended: (b)**: one action record, atomic, the secret never leaves
      the manager.
    - **Verbs**, each with its `As` form, `configure`, one action record:
      `CopyServerProfile(engine, from, profile)` copies `server@<from>.ini` byte for byte;
      `CopyInstanceProfile(from, profile)` copies `[<from>]` and every `[<from>/<m>]` in order.
      Refusals: the target's id and existence as the creates answer them, and `NoServerProfile` or
      `NoInstanceProfile` for the source. No instance uses the copy, so nothing renders and no fit
      is judged.
    - **Routes** (brief 26 CP.0, kept): `POST /api/profiles/server` `{engine, id, from}`;
      `POST /api/profiles/instance` `{id, from}`; `from` with `server` is 422
      `instance-profile-bad-source`; a missing source 422 `no-server-profile-named` or
      `no-instance-profile-named`, field `from`. 201 as the creates.
    - `pai`: `server-profile` has no create command today, so only `pai instance-profile create <p>
      --from <q>` (IP7d's verb grows it).
    - **Slices:** **CP1** (manager, client): both verbs on both transports; done when each copy's
      bytes and refusals are pinned. **CP2** (bff, `pai`): the `from` bodies and `--from`; done when
      the routes' 201 and refusals are pinned. **CP3** (fe, brief 26 section 12): done when the
      brief's acceptance list is green and the UX check passes.

### Convergence: idempotent apply, drift and the last good render (user, 2026-11-27): accepted (user, 2026-11-27)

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

**Checked on this node (2026-11-27, the tree after IP1, IP2 and IP3a).**
- A model profile save re-renders every instance whose instance profile has an entry for it:
  **met**. Every write goes through `check_and_write` and then `render_all_locked` (`service.rs`
  3108), which renders every instance from its instance profile. A render whose text is unchanged is
  left as it stands.
- A server profile save re-renders every instance whose instance profile names it: **met for what
  is rendered** (GT5's `load-mode` follows `Devices` through the same `render_all_locked`). The
  server profile itself is not rendered: the launch reads `server@<s>.ini` at start.
- Both answer the affected running instances: **not met**.
  - The model profile save's `running`/`restart` comes from `pai_core::assign::rows` over
    `assignments.ini` (`crates/bff/src/model_profiles.rs` 260, 612), a file IP2's migration removes,
    so after the migration it names no instance.
  - The server profile save answers one instance, the profile's single holder
    (`crates/bff/src/server_profiles.rs` 20-27), the exclusivity rule P1 removed.
  - This is a regression of the restart offer from IP2 on, and it must be fixed in 2.99.1.
- Today a fit failure on any instance refuses the whole save (`check_contents` judges every render),
  which is the opposite of choice 2.
- llama-server reads `models@<id>.ini` only at its start or on an explicit `GET /models?reload=1`
  (`tools/server/README.md`, "GET /models", llama.cpp v1.0.0), so a re-render changes nothing in a
  running instance until it restarts.

**The design.**
- **Two checks, two outcomes.**
  - *Intrinsic* checks judge the profile alone: the section rule, ids, key types and ranges, the
    tensor-rule syntax, the placement-key refusal. They refuse the save, as today.
  - *Fit* checks judge one instance on this node: the model files present, the memory estimate,
    `ModelsMax` and `load-on-startup`, the entry's devices against the server profile's `Devices`,
    the address. They no longer refuse the save. They decide, per instance, whether its new render is
    written.
- **The rendered pair is the last good state.** Each instance gets two rendered files beside
  `models@<id>.ini`: the existing one, and **`launch@<id>.ini`**. The latter is the server profile's
  text with the instance's address, which the launch reads in place of resolving `server@<s>.ini`
  (`launch::instance_command`, falling back to the resolution before the first render). After any
  write, `render_all_locked` builds both texts for every instance:
  - Fit passes: both are written (unchanged text still left alone).
  - Fit fails: neither is written. The pair on disk stays the last good one, and the instance is
    **not converged** with the first failing check's keyed refusal.
  - Same inputs, same pair: the render is a pure function of the profiles.
- **Not converged is derived, not stored.** It lives in the manager's memory, recomputed at its
  start (which renders every instance) and at every write. A file would only add a second truth.
  `ListInstances` gains `converged` (bool) and `reason` (`{key, args}` or null).
- **Drift (pending restart) is derived too.** `pai-manager run-instance` writes the SHA-256 of the
  pair it launches with into the instance's state folder (`.../state/<id>/applied`), which the
  instance's account can write and the manager can read (Linux before the exec; Windows the parent).
  `ListInstances` gains **`pendingRestart`**: the instance is running and the hash of the pair on
  disk differs from `applied`. A change reverted before a restart therefore shows no drift. Boot
  starts by systemd or the SCM need no manager bookkeeping.
- **The save's answer.** Every save that can re-render (model profile, server profile, instance
  profile and its entries, the instance's profile and address) answers `{running: [<instance id>…],
  notConverged: [{instance, key, args}…]}`. `running` lists the affected instances that are up and
  now drift. `notConverged` lists the affected ones that kept their last good pair. The manager
  computes both, not the bff (`assign::rows` leaves the bff).
- **The page.** The instance rows (Overview tile, instance page) show a "Pending restart" mark with
  the existing Restart, and a "Not converged" mark with the reason's text and a link to the instance
  profile. A save's status lists both sets, and the restart offer covers `running`. Wording is the
  designer's (briefs 16, 26 and the Overview's).
- **Later, not now.** A model-only change could apply without a restart through `GET
  /models?reload=1`, which unloads only the changed running models. It is one more apply mode to
  test; it waits for a need.

**Slices.**
- **IP3b** (building): the entry save, the server switch, and also the model and server profile saves
  answer `running` from the manager over the instance profiles. **Must land in 2.99.1** (it fixes the
  regression).
- **IP3c** (new, `pai-core` and `pai-manager`, test first):
  - the intrinsic and fit split in `check_contents`;
  - `launch@<id>.ini` rendered and read by the launch;
  - per-instance writes in `render_all_locked`, with not-converged in memory;
  - the `applied` hash from `run-instance`;
  - `ListInstances`' three fields; the saves' `notConverged`.
  Done when:
  - a model profile save that fits instance A and fails B's memory check lands: A's pair rewritten,
    B's pair byte-identical, B reported not converged with the memory refusal;
  - a later save that fits B converges it;
  - a running instance whose pair changed reads `pendingRestart`, and one whose change was reverted
    does not;
  - a manager restart reports the same states.
  Recommended for 2.99.1: the release changes the data model and the save semantics now.
  **Real-machine check:** after the deploy, a model profile save on this machine shows "pending
  restart" on `default` until the user restarts it.
- **IP4**: the instance rows gain `converged`, `reason`, `pendingRestart`; every re-rendering save
  answers `running` and `notConverged` (the contract and slices IP4a to IP4f: "Instance profiles",
  amendment, IP4).
- **Recorded at the IP3c review (2026-11-27):**
  - Fit is judged against the instance's pair **on disk** (the last good one), not against the
    sources as the write found them. Otherwise the next unrelated save would write a non-fitting
    pair and drop the instance from `notConverged`.
  - A save asks the state only of the instances whose pair drifts from their `applied` record, to
    build `running`.
  - An instance started before `applied` existed reads `pendingRestart` until its next start, so
    after the IP3c deploy `default` and `inkling` show it once.
  - **Model files present stay an intrinsic check on a node.** A missing file is a fact of the whole
    node, so every instance would refuse alike. It becomes a fit check per node with the director
    (step 14).
  - **`ModelsMax` against the render's `load-on-startup` count is a fit check of the instance**,
    because each instance has its own server profile.
  - The states reach the bff on every transport. The bus's `Instances` row keeps its signature, and
    a sibling method `InstanceStates()` answers `{id, converged, reason, pendingRestart}` per
    instance, as the pipe's `ListInstances` does. Built with no `As` form: it is answered to any
    caller, as `Instances` is, and reads only files. A manager without the method reads as all
    converged in the client (a skew of one deploy, no security effect).
  - Accepted at the re-review (2026-11-28): a `ModelsMax` change that leaves an instance over its
    cap is saved, and that instance is reported not converged as `load-on-startup-over-max`
    (args: count, cap, instance). A save whose pair bytes do not change asks no state. A label is
    metadata: its write renders and asks nothing. An instance with no `applied` record is never in
    a save's `running` (it already reads `pendingRestart`, once after the deploy).
- **IP6** (briefs 26, 16 and the Overview): the two marks and the status lists.

### Amendment: the instance profile switch judges the address it leaves (architect, 2026-12-09): proposed, not built

IP4's contract lists 409 `address-in-use [instance]` on `PUT /api/instances/{id}/profile`, and
`check_binding`'s doc names "the switch of an instance" among its callers, but
`Manager::set_instance_profile` (`service.rs` about l.3490) runs no address check: the address write
(`set_instance_address`), the create and the server profile save (`check_address`) do.

**What a switch can move** (checked 2026-12-09). The instance's address is its server profile's with
the record's `Hostname` and `Port` over it (`instance_cfg`, `launch::with_record_address`), and the
switch changes only the server profile. Every section a verb writes carries `Port` (the create's
`append_record`, `set_instance_address`; the shipped `crates/core/defaults/instances.ini`), and the
port rules are host-blind: one port per engine (`port_taken_by_engine`, "Uniqueness"), the components'
ports whatever the address (`component_port_taken`, "Default TCP ports"; NS4 rule 4 keeps a component
move off an instance's port). A switch therefore moves at most the host, and two bindings collide only
on one port: **no clash is reachable through the verbs.** It is reachable from a section with no
`Port`, whose port the server profile then supplies (server profiles still carry `Port` and
`Hostname`: the bff's server form, `server_profiles.rs`): the IP migration leaves such a section when
the old profile named neither key (`migrate_model.rs` about l.345), and a hand edit can. The switch
then lands the instance on another instance's, the web UI's or the gateway's port unchecked; the
second listener fails to bind, and when that is the bff at its next restart the web UI is gone with
no page to say why. The new host is not resolved either (the server profile's save resolved it; DNS
or a hand edit can have moved since).

| Option | Cost | Risk |
| --- | --- | --- |
| **A. The switch judges the address the instance would have after it (recommended)** | About fifteen lines over helpers that exist; one tester and coder round; no new key, no transport or bff change (the bff's `write_failure` already maps every refusal) | A clash already on disk from a hand edit refuses a switch that did not cause it; the address write is the way out, and the instance could not start there anyway |
| B. Write the invariant ("the record's `Port` is the instance's port") and drop the rows from the docs | Docs only | The Port-less shape stays unchecked; any later change that writes a section without `Port` reopens the hole silently |

**The rule (A).** After its own checks (`NoInstance`, `NoInstanceProfile`, `Changed`, in today's
order), `set_instance_profile` builds the config the instance would launch with: the text of the
server profile the NEW instance profile names (`server@<that>.ini`), with the record's `Hostname` and
`Port` of the instance's section over it, as `instance_cfg` does. A new profile naming no server
profile, or one whose file cannot be read, is judged on nothing (as `check_binding` skips such an
instance: its launch refuses it). Then, in the address write's order: `binding` (a host that does not
resolve is `UnresolvableHost`), `component_port_taken` of its port, `check_binding` with the instance
itself out of the walk, `port_taken_by_engine` of its port. Every refusal is the existing
`ManagerError`, nothing written; the bff answers as on the address route: 409 `address-in-use`
`[instance]`, 409 `bff-port-in-use` `[]`, 409 `gateway-port-in-use` `[]`, 422 `invalid-hostname`
`[host]`. A success answers the affected answer as today. `SetInstanceProfileServer` (the pool's
pointer, every instance on that profile) has the same exposure; the same judgment per instance whose
section names the profile is slice IA2, which can wait.

**Slices.**
- **IA1** (manager only). Done when, through `set_instance_profile` with nothing written on a refusal
  (record bytes unchanged): a section with no `Port` switched to a profile whose server profile's
  `Port` is another instance's port is `AddressInUse` naming that instance; the same with the port of
  `bff.ini`'s `Listen` names the web service and of `gateway.ini` the gateway; a server profile whose
  `Hostname` the test resolver refuses is `UnresolvableHost`; and a section carrying `Port` switched to
  a profile whose server profile binds another host on another instance's port is accepted (the
  record's port wins). The fixtures write the server profiles and the record directly (the verbs
  cannot make these shapes), and the server profile id differs from the instance id.
- **IA2** (manager only; built 2026-12-10, siblings on the same profile judged by their address on disk, before the write). The same judgment in `set_instance_profile_server`, for each
  instance whose record section names `profile`. Done when: the Port-less case above, through that
  verb, is refused with the pool's bytes unchanged.
- Docs after IA1 (`docs`): `crates/bff/README.md` (both rows of the route) and
  `fe/briefs/api-contract.md` keep the three 409 rows and add 422 `invalid-hostname`.

### Amendment: a default address for an instance (user, 2026-12-10): designed 2026-12-10, not built; superseded 2026-12-10 by "Bind addresses as a choice, and a dynamic port" below (its port rule kept, its `Hostname = 127.0.0.1` and `DefaultAddress` replaced by `Bind = localhost` and `DynamicPort`; DA1 to DA5 replaced by BL3, BL5, BL6, BL8)

The user asked for a "default" checkbox on an instance's bind address: ticked, host 127.0.0.1 and a port
the manager draws from the node's engine port pool (`[Node] EnginePorts`, `node.engine-ports`, NS4);
unticked, the instance's own Host and Port, as today. The user said "in the instance profile".

**What exists (read at eda3df96).** The address is the instance's since P1 ("Instance profiles",
decided 2026-11-26): `Hostname` and `Port` in its section of `instances.ini`, over its server profile's
(`launch::with_record_address`, `paths::instance_address`); `launch@<id>.ini` renders only the server
config with that address (`service.rs` `launch_render`), so the convergence digest moves when the host
or port moves and for nothing else in the section. `SetInstanceAddress(As)` writes both keys, an empty
host removing `Hostname` (`service.rs` `set_instance_address`, checks: `NoInstance`, re-key, `Changed`,
port range, control characters, `binding`, `component_port_taken`, `check_binding` with itself out,
`port_taken_by_engine`), then `write_record`, answering `Affected`. The create (`create_named`) with no
port named writes `Port = proposed_port(record, engine_ports(manager.ini))`, the lowest port of the
range no section, no instance's config, the bff and the gateway hold (refused `no-free-port`, 503 at the
bff), and no `Hostname` (the server profile's bind, `localhost` when unset:
`server_cfg::hostname_or_default`). `set_engine_ports` moves no instance: "the range is read at the
next create". The web UI: the instance page's Address section (`fe/src/InstanceAddress.tsx`, brief 26
26.14) beside its instance profile section (IP6f), `PUT /api/instances/{id}/address`
`{hostname, port}`; `pai instance address <INSTANCE> --host|--clear-host|--port` (`crates/cli/src/cli.rs`
`InstanceAddress`). The shipped record's `default` section has `Hostname = localhost`, `Port = 23620`
(`crates/core/defaults/instances.ini`).

**(1) Where the checkbox's state lives.**

| Option | Cost | Risk |
| --- | --- | --- |
| **A. A per-instance flag in the record (recommended)**: `DefaultAddress = true` in the instance's section, beside the `Hostname` and `Port` the manager wrote | One key the manager alone writes; launch, `binding`, the gateway and every reader of the address unchanged, since the record still holds the real `Hostname` and `Port` | A hand edit can set the flag over an address that is not the default: handled by reading the flag as ticked only when the address agrees (below) |
| B. An instance profile key (`DefaultAddress = true` in `[<p>]` of `instance-profiles.ini`): every instance running the profile takes the default | One key in the pool | The port still has to be drawn and kept per instance (several instances share a profile, P1), so the record carries it anyway and the profile key is a second switch over it; a profile switch (`SetInstanceProfile`, `SetInstanceProfileServer`) then moves addresses, which IA1 and IA2 just made judge only the host; one instance on an explicit address forces a profile of its own |
| C. No flag: "ticked" read as a section with no `Hostname` and no `Port` | No new key | That shape already means "the server profile's bind" (IP migration leftovers, hand edits, IA1), and a port nobody keeps cannot be a stable address |

A meets "in the instance profile" as the user sees it: the checkbox sits in the instance page's Address
section, the section the page shows with the instance profile it runs (IP6f); the instance profile pool
pages gain nothing. If the user meant a profile-wide policy (B), say so: it costs the profile switch
rules a second look and leaves the per-instance port where A puts it.

**(2) The rule (A).**
- **Ticked means the manager chose the address.** A tick writes three keys of the section: `Hostname =
  127.0.0.1`, `Port = <port>` and `DefaultAddress = true`. The literal, not `localhost`: `localhost`
  depends on the resolver and may name `::1` before `127.0.0.1` (RFC 6761 section 6.3 makes it loopback
  without fixing the family, https://www.rfc-editor.org/rfc/rfc6761#section-6.3), and the bff and gateway
  defaults are already 127.0.0.1.
- **When the port is drawn: when ticked and at a create, then kept.** The port is the instance's
  current one when that port is inside the range and no other instance, the bff or the gateway holds it
  (a tick of an instance already on a pool port changes only the host); else the lowest free port of the
  range, `proposed_port` with the instance's own section left out of the held list. Never at a start:
  systemd and the SCM start enabled instances at boot without asking the manager, `run-instance` reads
  the record and takes no lock, the gateway and every client read the record's port, and a port that
  moved at each start would break saved URLs and move the launch digest every boot.
- **Pool exhausted at a tick:** `no-free-port` with the range, nothing written, the box stays unticked
  (503 at the bff, as the create). A range that cannot be read: `engine-ports-invalid` or `Io`, nothing
  written.
- **A kept port taken later** by another instance, the bff or the gateway: not reachable through the
  verbs (`port_taken_by_engine` at every address write and create; NS4 rule 4 keeps a component off an
  instance's port). By a foreign process: llama-server fails to bind at its start, the unit fails, as
  with an explicit port today (P1's accepted limit: the record is judged, not live sockets). No re-draw
  on its own; the way out is to untick and type a port.
- **A range that moves** (`node.engine-ports`) leaves every kept port where it is, as today. The row
  reads ticked only while the address agrees (next point), so an instance whose port the new range
  leaves outside reads unticked, its port shown; ticking it again draws in the new range.
- **What the row says.** `address_default` is true only when the section has `DefaultAddress = true`
  AND `Hostname` is `127.0.0.1` AND `Port` lies in the current range: the box never claims a default the
  record does not hold, and a hand edit fails to the explicit reading, which is what runs.
- **Unticking is an explicit address write.** `SetInstanceAddress` also removes `DefaultAddress`; the
  page fills the two fields with the kept values, so an untick that changes nothing moves no byte of the
  launch and asks no restart. Ticking back re-draws by the rule above, which keeps the port when it is
  still a free pool port.

**(3) After the upgrade.** No migration: a section without `DefaultAddress` is unticked and runs its
`Hostname` and `Port` as today. The shipped `default` (`localhost:23620`) reads unticked; one tick moves
it to 127.0.0.1 and keeps 23620 (in the default range 23620-23699). A create through the web UI or `pai`
that names no address is ticked (decision 2, recommended): it already draws the port, so the change is
`Hostname = 127.0.0.1` written in place of the server profile's bind. A create that names a host or a
port stays explicit.

**(4) Verbs, routes, commands.**
- **Manager.** New `SetInstanceAddressDefault(instance, revision)` and its `As` form, answering
  `Affected`, guarded as `set_instance_address` (principal gate, `configure`, the `writing` lock, one
  `record_action`): `NoInstance`, re-key, `Changed`, the port by the rule above (`engine-ports-invalid`,
  `no-free-port`), `binding` of 127.0.0.1 plus the port, `component_port_taken`, `check_binding` with
  itself out, `port_taken_by_engine`; then the three keys and `write_record`. A new verb, not a field on
  `SetInstanceAddress`: the pipe parser ignores unknown JSON fields, so an older manager would run a
  ticked write as an explicit one. `SetInstanceAddress` removes `DefaultAddress` in the same write. The
  create with no host and no port writes the three keys. The `Instances` row appends `address_default`
  (bus: a `b` at the row's end; pipe: a field, absent read false).
- **Protocol.** Both are protocol changes (a new method, a longer bus row). Fold them into the unshipped
  PROTOCOL 10 if no release is cut first (2.99.4 was tagged 2026-12-09, before NS7b made it 10; the
  `SetNodeSettingAs` precedent folded into an unshipped 9); else 11. `pai_core::client` gains the method
  on the trait and both transports, `pai-app`'s `Backend` a passthrough.
- **bff.** `PUT /api/instances/{id}/address` takes a second body, `{"default": true}`, mapped to the new
  verb with the record text as the revision, as today; `{hostname, port}` is unchanged; a body mixing
  them, or `"default": false`, is 400 `address-malformed` (an untick is a `{hostname, port}` body). The
  200 answers `{running, notConverged, hostname, port}`, the last two read from the record after the
  write on the same connect, so the page shows the drawn port without waiting for its poll. Refusals as
  the route maps them today, plus 503 `no-free-port` and 422 `engine-ports-invalid` from the create's
  mapping. `GET /api/instances` rows gain `addressDefault`.
- **`pai`.** `pai instance address <INSTANCE> --default`, in conflict with `--host`, `--clear-host`,
  `--port`, printing the address written; any of those three unticks.
- **Restart effect.** As every address write: `write_record` re-renders, `launch@<id>.ini` moves only
  when the host or the port does, a running instance whose launch moved is in `running`, its row
  `pendingRestart` until it restarts. The manager restarts nothing. The flag alone moves no digest.

**Trust boundaries.** Unchanged: the browser to the bff (session, `Host`, `Origin` and `Sec-Fetch-Site`
guards), the bff to the manager as the signed-in `pai` member (`As`, `configure`), `pai` over D-Bus or
the pipe with polkit or the token's group. The new verb takes no caller text into the file: the host
and port are the manager's own. A `pai` member can already bind any address; ticking narrows the bind
to loopback. Fails closed: an unreadable range or record refuses with nothing written; a flag the
address contradicts reads unticked.

**Not changed.** The drawn views (no component, account, port or route group changes); server profiles'
`Hostname` and `Port`; the gateway (it reads the record's port).

**Slices (each test first; Linux, the Windows code type-checked).**
- **DA1** (manager, client). Done when, with the server profile id differing from the instance id:
  `SetInstanceAddressDefault` on a section at `0.0.0.0:<a pool port>` writes `Hostname = 127.0.0.1`,
  keeps the port, adds `DefaultAddress = true`, every other byte kept; on a section at a port outside
  the range writes the lowest free port of the range, its own old port not counted as held; a full range
  is `no-free-port` with the record bytes unchanged; a wrong revision is `Changed`; a running instance
  whose port moved is in `running`, and a tick that moves neither host nor port answers none;
  `SetInstanceAddress` removes the flag; the `Instances` row's `address_default` is true only for flag
  plus 127.0.0.1 plus a port in the range (three negative cases); both transports carry the verb, its
  `As` form and the row field.
- **DA2** (manager). Done when a create naming no host and no port writes the three keys, and one naming
  either writes neither `DefaultAddress` nor a host it was not given. (Only with decision 2 (a).)
- **DA3** (bff, `pai`). Done when `{"default": true}` answers 200 with the drawn `hostname` and `port`, a
  mixed body and `"default": false` are 400 `address-malformed` with the manager not called, a full range
  is 503 `no-free-port`, the list rows carry `addressDefault`, and `pai instance address X --default`
  sends the verb and refuses `--default` with `--port`.
- **DA4** (web UI, after the designer's brief): the checkbox in the Address section, the fields
  disabled showing the kept address while ticked, filled with it on untick.
- **DA5** (docs): `crates/bff/README.md`, `fe/briefs/api-contract.md`, `crates/README.md` (the verb
  and the record key).

**Decisions for the user (answered 2026-12-10: (a) to all three).**
1. Where the checkbox lives: (a) per instance, a flag in `instances.ini` shown in the instance page's
   Address section; (b) a key of the instance profile that sets it for every instance running it.
2. A new instance created with no address: (a) ticked (127.0.0.1 and a drawn port); (b) unticked, as
   today (the server profile's host and a drawn port).
3. A tick on an instance already on a free pool port: (a) keep its port, change only the host; (b)
   always draw the lowest free port.

## Bind addresses as a choice, and a dynamic port (user, 2026-12-10, `PLAN.md` step 13f "the bind address as a list"): designed 2026-12-10, BL1 to BL5u built 2026-12-11 (5e690979 to b46560ac), reconciled with the code by BL8a (2026-12-11); BL5n (91b0caba) and BL8b built 2026-12-11; BL3d, BL6, BL7 and the rest of BL8 not built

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
   between them, so a trim is how it reads back; a trimmed name cannot carry a leading or trailing space into the INI line,
   which was the rule's purpose). Only the literal `lo` is refused as a loopback interface (`bind-loopback-interface`): it is
   the only loopback name on Linux, decided in the grammar with no interface list; Windows' loopback pseudo-interface, if named,
   resolves to the loopback addresses localhost gives, so it adds no reach (accepted, never run on a real machine). `=` is
   refused besides `,`, `;`, `#` and control characters (stricter, harmless: no interface on this node has one).
2. **Code is the decision: the row's `dynamicPort`** reads the stored `DynamicPort` flag alone (`service.rs` instance rows). The
   design's "and the port lies in the current range" would show every dynamic instance as explicit after the administrator
   moves `[Node] EnginePorts` (a range move leaves kept ports alone), hiding a flag that is still stored and would act at the
   next save. With the flag shown as stored, a save with Dynamic ticked of an instance whose port is outside the range draws a
   new port, as the dynamic rule (3) says; the page shows the drawn port at once (BL5b's read-back).
3. **Design is the decision: the launcher's 30 s wait on Windows.** Built on Linux only (`manager.rs`, `#[cfg(unix)]`), because
   on Windows the launch command is built before the SCM dispatcher runs, and a process must call `StartServiceCtrlDispatcher`
   "within 30 seconds" of starting (https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-startservicectrldispatchera).
   The wait therefore moves inside `instance_main`, after the service registers, reporting `SERVICE_START_PENDING` while it
   waits: slice **BL3d** (built 2026-12-11, type-checked; the wait hint is three polls).
4. **Design is the decision: the first-install `bff.ini`.** Built by **BL8b** (2026-12-11): the packages
   write `Bind = localhost` and `Port = 23601` (`xtask/src/linux/system_files.rs` 661 and 986, `xtask/src/windows/package.rs`
   674), so a fresh node no longer waits on the conversion, which restarted nothing (`convert_listen_at_start`) while the bff unit
   is not ordered after the manager (`bff_unit`, no `After=private-ai-manager.service`). An upgraded node's earlier `Listen` is
   still converted at the manager's start. `bff.ini` is no dpkg conffile (postinst writes it), so the conffile reason that keeps
   `gateway.ini`'s `Listen` does not apply.
5. **Design is the decision: `pai node show`** prints each listen setting's single address (`effective`, from
   `single_socket_ip`), which names one socket of `localhost` or of several interfaces: slice **BL5n**.
6. **Text corrected: the protocol.** Tag 2.99.4 has `PROTOCOL = 8` (`crates/manager/src/manager/pipe.rs` 58 at the tag); 9
   (NS4) and 10 (NS7b, BL2, BL3b) are both unshipped, so every BL method and row is in PROTOCOL 10.

### What exists (read at 4e79dd21)

- **llama-server already binds a list.** `--host` takes "IP addresses to listen on, comma-separated, or UNIX socket paths ending
  in .sock; with multiple TCP addresses, :: binds IPv6 only" (llama.cpp v1.1.1, the clone this node builds, `common/arg.cpp` 3339-3353;
  `pai_core::net_ifaces`'s header dates it to v0.5.0, #28690). `server-http.cpp` gives each host its own `httplib::Server`, sets
  `IPV6_V6ONLY` on every one when there are two or more TCP hosts (lines 213-233), and refuses `--port 0` with several; one bind that
  fails stops them all and the server exits (lines 625-657). With ONE host, cpp-httplib sets `IPV6_V6ONLY` to its default `false`
  explicitly on the socket (`vendor/cpp-httplib/httplib.cpp` 2688, `CPPHTTPLIB_IPV6_V6ONLY false`), so `--host ::` alone is dual
  stack whatever the OS default. **So no patch and no socket proxy is needed**: the task's premise that llama-server binds one host
  is true only of the framework's own code, not of the engine.
- **The framework already carries a list for instances.** `Hostname` (record over server profile, `launch::with_record_address`) is
  parsed with `net_ifaces::parse_hosts` (`,`, trimmed); the manager's `binding` resolves every entry (`service.rs` 1309) and
  `addresses_collide` treats an unspecified address as colliding with all. The launch passes `--host <Hostname>` as written
  (`launch.rs` 53), so a NAME (`localhost`) is resolved by llama-server, which binds the first address that works: `localhost`
  is one loopback, not both.
- **The bff and the gateway bind one socket**: `tokio::net::TcpListener::bind(addr)` (`crates/bff/src/serve.rs` 37,
  `crates/gateway/src/run.rs` 149) from one `ip:port` (`bff_cfg::parse_listen`, `gateway_cfg`). Rust's std and tokio set no
  `IPV6_V6ONLY`, so `[::]` follows the OS default: dual stack on Linux while `net.ipv6.bindv6only = 0` (ipv6(7)), IPv6 only on
  Windows ("By default, an IPv6 socket created on Windows Vista and later only operates over the IPv6 protocol",
  https://learn.microsoft.com/en-us/windows/win32/winsock/dual-stack-sockets).
- **Interface enumeration exists and is broken under the units.** `pai-core` has `if-addrs` 0.15 (`net_ifaces::interfaces`, IPv4
  only, loopback and link-local dropped), served by the bff in the server document (`crates/bff/src/server.rs` 124). `if-addrs`
  calls `getifaddrs` (`posix.rs` 51), which glibc answers over a netlink socket, and the bff's and the gateway's units allow only
  `RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6` (`xtask/src/linux/system_files.rs` 312, 352). Measured on this node
  2026-12-10: `systemd-run --user -p RestrictAddressFamilies="AF_UNIX AF_INET AF_INET6" hostname -I` fails "Address family not
  supported by protocol"; with `AF_NETLINK` added it prints the addresses. So the bff's `interfaces` list is empty under the
  packaged service today (a defect this design removes). `if-addrs` lists addresses, not interfaces: an interface with no address
  (`enp20s0`, DOWN on this node) is absent; on Windows its `name` is the adapter's `FriendlyName` and `adapter_name` its GUID
  (`windows.rs` 36-44).
- **Ports are already unique per node**: an engine's port belongs to one instance whatever the host (`port_taken_by_engine`, UL1b),
  and a component's port is no instance's and not the other component's, whatever the address (NS4 rule 4). Address collisions
  therefore matter only against foreign processes, which the component probe (NS4 rule 5) and the instance's own bind meet.
- **Units**: the instance template and the gateway have `Wants=`/`After=network-online.target`; the bff has neither. On this node
  `network-online.target` was reached 15 s before `enp19s0` had its address (PLAN.md, 2026-12-07 RCCL note): the target means what
  the network manager says it means and promises no address on a given interface (https://systemd.io/NETWORK_ONLINE/).

### (1) How each service listens on several addresses

| Option | Cost | Risk |
| --- | --- | --- |
| **A. Resolve the choice to IP literals, one socket per address (recommended)**. The bff and the gateway open the sockets themselves (`socket2`, already in the lock at 0.6.5, then `tokio::net::TcpListener::from_std`); an instance gets `--host <ip>,<ip>` from its launcher | One resolver and one socket opener in `pai-core`, used by all three; llama-server untouched; the same on Linux and Windows | An address that appears after the bind is not served until the service rebinds: the bff and the gateway re-resolve (2), an instance only at its next start |
| B. `SO_BINDTODEVICE` on one wildcard socket per interface | Follows DHCP changes by itself; unprivileged since Linux 5.7 when the socket is not yet bound to a device (kernel commit c427bfec18f2, "enable SO_BINDTODEVICE for non-root users", first in v5.7), so `CAP_NET_RAW` is not needed on this node's 7.0 kernel; a local connect to the interface's own address was accepted (measured 2026-12-10, `[::]` with `IPV6_V6ONLY` 0 bound to `enp19s0`, connect to 192.168.50.210) | Linux only (Windows has no equivalent for a listener), so two code paths; llama-server would need a patch (an httplib socket option per host) carried at every release; a removed and recreated interface (USB NIC) gets a new index and the socket goes deaf until restarted |
| C. A socket proxy in front of each instance (manager or gateway forwarding) | llama-server binds loopback only | A second hop on every token stream, a process holding every instance's public ports, its own failure modes; pointless since llama-server binds a list |

**A.** Option B stays possible later for the bff and the gateway alone if re-resolving proves too slow; nothing in A blocks it.

**The three choices, resolved** (one function, `pai_core::bind::resolve(bind, interfaces) -> Vec<IpAddr>`, pure over the list it is given):
- **all**: one socket on `[::]:<port>` with `IPV6_V6ONLY` set to 0 explicitly (`socket2::Socket::set_only_v6(false)`), so it is dual
  stack on Linux whatever `bindv6only` says and on Windows (the Microsoft page above: set the option to zero before the bind). Where
  IPv6 is off (the `AF_INET6` socket cannot be created or `[::]` cannot be bound), `0.0.0.0:<port>`. An instance gets `--host ::`
  (one host, dual stack as above).
- **localhost**: `127.0.0.1` and `::1`, each its own socket, `::1` with `IPV6_V6ONLY` 1; `::1` left out when the loopback interface
  has no IPv6 address (IPv6 disabled), so a node without IPv6 does not fail every start. An instance gets `--host 127.0.0.1,::1`
  (or `127.0.0.1`), literals, never the name `localhost`. llama-server's own tool guard counts both as loopback (`server.cpp` 265).
- **interfaces**: every IPv4 address and every IPv6 address that is not link-local (a link-local needs a zone in every URL and is not
  routable) of each named interface, in the order named, each its own socket with `IPV6_V6ONLY` 1. The name `lo` is
  refused: localhost is the one way to say loopback (as built, the literal `lo` only: "As built" 1).
- **localhost with interfaces** (decision 2 (a)): the union, no duplicates. `all` never combines with anything (overlap is
  undefined in llama-server and `EADDRINUSE` in ours).
- **Never a fallback to the wildcard.** A choice that resolves to no address listens on nothing (the bff and the gateway) or does
  not start (an instance): fails closed.

### (2) What "by interface name" means at run time

- **Resolved by each listener, from the kernel's list at that moment.** The manager stores names; nothing stores an interface's
  addresses.
- **The bff and the gateway follow the interface.** At start they resolve and bind; then every **10 s** (a choice, not measured;
  the gateway already ticks every 5 s) they resolve again when the choice names an interface, bind a new address, and close the
  socket of an address that is gone. A DHCP renewal with the same address changes nothing; a new address is served within 10 s;
  an interface that disappears closes its sockets and the service keeps running on what is left, possibly nothing, with one log line
  when the set becomes empty and one when it is not any more; one that comes back is served again. A bind that fails on a new
  address (a foreign process holds the port there) is a log line and is retried at the next tick. Sessions and requests in flight
  on other sockets are untouched. `all` and `localhost` never change and are not re-resolved.
- **A start with no address** (the boot race of 2026-12-07): the bff and the gateway start, listen on what exists, and pick the
  address up within 10 s. So the bff unit needs no `After=network-online.target`, which systemd advises servers not to wait for
  (https://systemd.io/NETWORK_ONLINE/); the gateway keeps the one it has (it also waits for the manager's first answer).
- **Instances bind at their start only.** The launcher (`run-instance` before its `exec` on Linux, `instance_main` before it
  spawns on Windows) resolves the instance's choice and passes the literals. It waits for an address up to **30 s** (polled each
  second; built on Linux, on Windows after the service registers, BL3d: "As built" 3) when the choice names an interface and none of its interfaces has one yet, then starts with what exists, and exits with
  one journal line naming the interfaces when there is still nothing (the unit's `Restart=on-abnormal` does not retry a clean
  error exit: the instance is `failed`, shown on its page). The unit keeps `After=network-online.target`.
- **An instance does not follow a later change.** llama-server cannot rebind, and a restart unloads its models and drops every
  conversation's cache (minutes of prefill): the manager restarts nothing on its own (decision 4 (a)). The instance keeps serving
  the addresses it bound while they exist; an address gone is a dead socket, a new one is not served until its next start. BL7
  (later) makes the row say so: the manager compares the `--host` of the running process (its argv, which already carries the
  port: "A value the running server uses is in its argv") with today's resolution, and the row gains `bindMoved`.
- **Windows** (never run on a real machine): the same code; `if-addrs` reads `GetAdaptersAddresses`, the name is the adapter's
  friendly name (decision 7 (a)), the dual-stack socket needs the explicit `IPV6_V6ONLY` 0 (above). The SCM has no
  `network-online` equivalent, which the 10 s re-resolve and the launcher's 30 s wait cover. Windows Firewall's inbound rules are
  unchanged by this design. The gateway has no Windows package until GW8.
- **Linux units**: the bff's and the gateway's `RestrictAddressFamilies=` gain `AF_NETLINK`, so `getifaddrs` works (measured
  above, as an unprivileged user). The dump is what any local user may read (measured: the same `hostname -I` as a plain user);
  changing the network through a route socket needs `CAP_NET_ADMIN`, which both units drop (`CapabilityBoundingSet=` empty):
  netlink(7) states the privilege only for multicast groups and `NLM_F_ATOMIC`
  (https://man7.org/linux/man-pages/man7/netlink.7.html), so the rule for changes is unverified on a man page. Both units
  ship in the framework's packages, so the standing deploy carries the change; the instance template is untouched (it restricts no
  family).

### (3) How the setting is stored and written

**One grammar, `pai_core::bind`.** A bind value is `all`, or a comma list of members, each `localhost` or an interface name; written
canonically as `all`, `localhost`, `eno1, wlan0`, `localhost, eno1`. Its check, `checks::bind_value`, used by the manager for all
three services so the CLI and the web are judged alike, keyed refusals in `checks.rs`, `Refusal::text` and both strings files:
- grammar: non-empty, members distinct, `all` alone (`bind-invalid`);
- a name: 1 to 15 bytes on Linux (`IFNAMSIZ` is 16 with the NUL, netdevice(7)), up to 256 characters on Windows; no `,`, `;`, `#`,
  `=` or control character, each member trimmed (`bind-invalid`): a name is written into an INI line and must not forge one;
- the loopback interface `lo` named (`bind-loopback-interface`; "As built" 1);
- a name the machine does not have now (`bind-interface-unknown`, the name), EXCEPT a name the stored value already holds: an
  unplugged USB NIC must not block a port change, and the raw-line exemption is this project's rule for hand-held values;
- **the choice resolves to no address now** (`bind-no-address`): saving the web UI onto an interface with no address would cut the
  administrator off, and an instance would not start. One rule for the three.

**The port is a field of its own**, the same rules as today (components: 1024 to 65535, outside `[Node] EnginePorts`, not the other
component's, not an instance's; instances: `checks::PORT`, `port_taken_by_engine`, `component_port_taken`).

**Files.**

| File, section | New keys | Earlier key | Upgrade |
| --- | --- | --- | --- |
| `bff.ini` `[Bff]` | `Bind`, `Port` | `Listen = ip:port` | `Listen` is read as today while there is no `Bind` (decision 1 (a)); the manager's first save of the new form writes `Bind` and `Port` and removes `Listen` in one write. A `Bind` without `Port` takes `Listen`'s port, else `DEFAULT_LISTEN`'s (8590, NS5's rule that an upgrade moves nothing) |
| `gateway.ini` `[Gateway]` | `Bind`, `Port` | `Listen` | The same, default port 23600. `gateway_cfg::parse` today refuses any other key, so it must accept the two before any manager writes them (BL1 before BL2), or a saved file stops the gateway |
| `instances.ini` `[<id>]` | `Bind`, `DynamicPort = true` (beside the real `Port`) | `Hostname` (record or server profile) | A section without `Bind` runs `Hostname` as today (P1); writing `Bind` removes the section's `Hostname`, and `SetInstanceAddress` (the explicit host, kept for scripts) removes `Bind` and `DynamicPort` |

- **Fresh installs.** The packages' first-install `bff.ini` writes `Bind = localhost` and `Port = 23601` instead of `Listen =
  127.0.0.1:23601` (`system_files.rs` 661, 986; `xtask/src/windows/package.rs` 674, the MSI's `BffConfigFile`; built by BL8b,
  2026-12-11: "As built" 4). `gateway.ini` is a dpkg conffile that the manager
  already rewrites (NS4): changing its shipped text would make dpkg ask about the file on every node where a save happened, so the
  shipped text keeps `Listen = 127.0.0.1:23600` and the first save converts it. The shipped `instances.ini` keeps its
  `default` section as it is (an upgrade moves nothing; the re-key already gave this node's `default` an id).
- **Launch.** `launch@<id>.ini` (the manager's render whose digest is convergence) gains a `Bind = <canonical value>` line, a new
  `ServerConfig` field rendered only into launch files, never into a server profile; the digest therefore moves when the choice or
  the port moves, never when an interface's address does. The launcher turns `Bind` into the `--host` literals at start (2).
- **Dynamic port, instances only** (decision 5 (a), the coordinator's reading, agreed): the pool `[Node] EnginePorts` is the
  engines' and NS4 rule 3 already keeps the bff and the gateway out of it; a web UI or a gateway whose port can move breaks every
  bookmark and client. The rule is the address default's (6ee008f3), unchanged: drawn when ticked and at a create, kept after; the
  instance's current port is kept when it is inside the range and no other instance or component holds it, else the lowest free
  port of the range (`proposed_port` with its own section left out); never at a start; `no-free-port` with nothing written when the
  range is full; a range that moves leaves kept ports alone. The row reads `dynamicPort` from the flag alone ("As built" 2: a range
  move must not hide a stored flag); a save with the flag ticked and the port outside the range draws a new one. Unticking keeps the port and writes no launch byte.
- **The single "default" checkbox goes** (decision 6 (a)): "default" is now the pair a new instance is created with, `Bind =
  localhost` plus `DynamicPort = true`, which is also what the address default meant, made to cover both loopbacks. DA1 to DA5
  are replaced by BL3, BL5, BL6 and BL8.

**Manager verbs** (all guarded by `configure`: polkit `org.privateai.manager.configure` for `pai` members, the `pai` token on
Windows, `As` for the bff vouching for a current `pai` member; one `record_action` each, the value never logged beyond what a key's
text shows; under `writing`):
- **`NodeInterfaces()`**, no `As`, no right (as `NodeSettings`): `[{name, up, loopback, addresses: [{ip, scope}]}]`, `scope` one of
  `loopback`, `link-local`, `private` (RFC 1918, `fc00::/7`), `public` (any other unicast). Read by the manager (root or LocalSystem,
  no family restriction): names from `if_nameindex` on Linux (nix 0.31's `net` feature: interfaces without an address included),
  addresses from `if-addrs`; on Windows `if-addrs` alone (an adapter without an address is not listed, accepted). The manager is the
  reader because it is the judge of `bind-interface-unknown`: the list the page offers and the list the check reads are one.
- **`SetNodeSetting(As)`** for `web.listen` and `gateway.listen`: the value is either today's literal `ip:port` (kept: it is the
  way back the moved panel prints for an earlier address, and it writes `Listen` and removes `Bind`/`Port`) or a JSON object
  `{"bind": "<canonical>", "port": <n>}` (a value starting with `{`). `expected` is the setting's `revision` from `NodeSettings`: the
  section's `Bind`, `Port` and `Listen` lines as they stand, so a concurrent edit of either is `Changed`. The probe (NS4 rule 5)
  binds every resolved address, `IPV6_V6ONLY` as the service will, on port 0 where the new port is the one the component holds.
  Restart effects as today: `web.listen` restarts the bff after the 2 s grace (NS5), `gateway.listen` is a `try-restart`.
- **`NodeSettings()`** rows for the two listen settings gain `bind` (canonical, or `null` for an earlier `Listen`), `port`,
  `legacy` (the `Listen` literal, or `null`), `revision` and `urls` (below).
- **`SetInstanceBind(instance, bind, port, dynamic, revision)`** and its `As` form, answering `Affected` (the address default's
  checks and write path with the bind check above in place of the host): `NoInstance`, re-key, `Changed`, `bind_value`, the port by
  the dynamic rule or as typed, `component_port_taken`, `check_binding` with itself out (on the resolved addresses), then `Bind`,
  `Port`, `DynamicPort` set or removed, `Hostname` removed, `write_record`. A new verb, not fields on `SetInstanceAddress`: the pipe
  parser ignores unknown JSON fields, so an older manager would run it as an explicit write. The create with no address writes
  `Bind = localhost`, a drawn `Port`, `DynamicPort = true`; a create naming a host or port stays explicit.
- **`Instances` rows** append `bind` (canonical or empty), `dynamic_port`, `urls` (bus: at the row's end; pipe: fields, absent read
  as empty or false).
- **`check_binding`** and `binding` judge a `Bind` on its current resolution (all as both unspecified addresses); `Hostname` as today.
- **Protocol.** New methods and longer rows: folded into PROTOCOL 10 (2.99.4 shipped protocol 8; 9 and 10 are unshipped: "As built" 6),
  built so. `pai_core::client` gains the methods on the trait and both transports, `pai-app`'s `Backend` a
  passthrough.

**bff routes** (session, `Host`, `Origin` and `Sec-Fetch-Site` guards, as every read and write):
- `GET /api/node/interfaces`, from `NodeInterfaces` (5 s, the read bound), the list both pages offer.
- `PUT /api/settings/{web.listen|gateway.listen}` takes `{value: {bind, port} | "ip:port", expected}`; the answers as NS4b and
  NS5c (200 `{url}` when the web UI moves, 204 when nothing changed).
- `PUT /api/instances/{id}/address` takes a third body `{bind, port, dynamicPort}` (`port` absent or null when `dynamicPort`),
  mapped to `SetInstanceBind` with the record text as the revision; `{hostname, port}` unchanged; a body mixing the shapes is 400
  `address-malformed` with the manager not called. 200 `{running, notConverged, bind, port}`, the last two read back after the write
  so the page shows a drawn port at once. 503 `no-free-port`, 422 `engine-ports-invalid` and the `bind-*` keys as the create maps
  them. `GET /api/instances` rows gain `bind`, `dynamicPort`, `urls`.
- The server document's `interfaces` (`crates/bff/src/server.rs` 124, empty under the unit today) reads the manager's list too, or
  goes with the server profile page's Hostname rows if the designer retires them; not this section's decision.

**`pai`**: `pai node set web-listen|gateway-listen --bind <all|localhost|names> --port <n>` beside the literal form;
`pai node show` prints the bind and the urls (BL5n, 91b0caba); `pai instance address <I> --bind <...> (--port <n> | --dynamic-port)`, `--bind` in
conflict with `--host`/`--clear-host`; `pai node interfaces` lists `NodeInterfaces`. Texts in `cli.toml`.

### (4) What the links and the gateway's backends use

One rule, `pai_core::bind::urls(bind, port, interfaces)`, computed by the manager on today's resolution (the urls in the reads above)
and by the bff and `pai` where they already compute one:
- `all`: `http://127.0.0.1:<port>/` for a client on the machine; the page's own host name with the port for a browser elsewhere
  (today's `clientUrl` and `moved_url` wildcard rule, unchanged);
- `localhost` (alone or with interfaces): `http://127.0.0.1:<port>/` first;
- interfaces: each address, IPv4 first, IPv6 bracketed, in the order named.
- **The gateway's backend** for an instance is the first url's host: 127.0.0.1 for `all` (the dual-stack `::` socket accepts IPv4)
  and for `localhost`, else the first IPv4 of the first interface, else its first IPv6. Re-read at each `GatewayConfig` (5 s), so it
  follows the interface; an instance still bound to an old address fails its probe and is down until restarted (BL7 says why). No
  address: no row, as "an address that does not resolve" already is.
- **The bff's moved link** (`moved_url`): `all` as today's wildcard; `localhost` as today's loopback (`http://127.0.0.1:<port>/`,
  the fe warning a remote browser); interfaces: the request's `Host` when it is a literal among the new addresses, else the first
  url. `pai web` opens the first url. Settings > Gateway's Client base URL shows the first url, or for `all` today's page-host rule.

### (5) Security

- **Trust boundaries**: unchanged. Browser to bff (session and guards), bff to manager as the signed-in `pai` member (`As`,
  `configure`), `pai` over D-Bus or the pipe (polkit with the user's own password, `auth_self_keep`; the Windows `pai` token). The
  bff and the gateway gain no write: they only read the interface list for their own binds.
- **Who may bind a service to the network**: only `configure`, the group `pai`, as every address today. A `pai` member can already
  type `0.0.0.0`; the choice adds no reach, it only names interfaces. A stolen session can move the web UI or an instance onto a
  public interface: the same power it has today with a literal.
- **What the page says** (designer's wording, architecture's constraint): every choice other than localhost carries the line that
  the service is reachable from the network over plain HTTP; when the choice includes an address of scope `public`, or is `all` on
  a machine that has one, the save asks for a confirmation naming the public address, because the web UI's sign-in, an instance's
  unauthenticated API and the gateway's key would cross the internet in clear (decision 3 (a): warn and confirm, consistent with the
  user's acceptance of plain HTTP on the LAN, 2026-11-17). The manager cannot know a NAT or a firewall: `public` is the address's
  class, not reachability, and the text says so.
- **Caller text**: an interface name is checked for control characters, `,`, `;` and `#` before it is written, must exist on the
  machine, and is never passed to a shell or to llama-server: the engine receives IP literals the manager's own resolution
  produced, so no getaddrinfo of caller text. An instance with server tools on and no API key on a non-loopback bind is refused by
  llama-server itself at start (`server.cpp` 265-271); the manager does not add a second rule (preference: one place).
- **Fails closed**: a refusal writes nothing and restarts nothing; a choice that resolves to nothing listens on nothing, never on
  the wildcard; an unknown name is refused at save and resolves to nothing at run time; an unreadable interface list (a failed
  `getifaddrs`) is "no address", logged.
- **`AF_NETLINK`** on two hardened units: route dumps for an account with no capability (section (2); the privilege on changes unverified on a man page).

### Not changed

The drawn views (no component, account, port or route group: a property of existing listeners); server profiles' `Hostname` and
`Port` (the fallback for a section with neither `Bind` nor `Hostname`, IA1 and IA2's subject); the engines' range and its verb; the
gateway's relay, keys and pull.

### Slices (each test first; Linux checked, the Windows code type-checked, CI where named)

- **BL1, `pai-core`: the grammar, resolution and sockets.** `pai_core::bind` (parse, canonical text, `resolve` over an injected
  interface list, `urls`, scope classes), `checks::bind_value` with its keys, `open_listeners(addrs, port)` over `socket2` with the
  `IPV6_V6ONLY` rules and the `[::]` to `0.0.0.0` fallback, and `bff_cfg`/`gateway_cfg` reading `Bind` and `Port` beside `Listen`.
  **Done when**: the parse table (all alone, members distinct, a 16-byte name, `,`/`;`/`#`/newline refused); `resolve` gives `[::]`
  for all, `127.0.0.1` and `::1` for localhost and only `127.0.0.1` when the list's loopback has no IPv6, an interface's IPv4 and
  global IPv6 but not its `fe80::`, nothing for an unknown name, the union without duplicates for `localhost, eno1`; an `all`
  listener on loopback port 0 accepts a connect to `127.0.0.1` and to `::1` (dual stack set explicitly); `gateway_cfg::parse`
  accepts `Bind`/`Port` and still refuses an unknown key; a `Bind` without `Port` takes `Listen`'s port, else the default.
- **BL2, the manager: interfaces and the two listen settings.** `NodeInterfaces` on both transports and the client, the JSON value
  of `web.listen`/`gateway.listen`, the `revision`, the multi-address probe, the read's new fields, `check_binding` on a `Bind`.
  **Done when**, with a fake interface list and the fake component control: a save of `{"bind":"localhost","port":23611}` writes
  `Bind` and `Port`, removes `Listen`, keeps every other line, and restarts the bff once after the grace; an unknown interface, a
  loopback interface, `all, eno1` and a choice with no address each write nothing and restart nothing; an unknown name the file
  already holds passes; a stale `revision` is `Changed`; the literal form still writes `Listen` and removes `Bind`/`Port`; the
  probe is asked every resolved address; a non-member is refused.
- **BL3, the manager: an instance's bind and dynamic port.** `SetInstanceBind(As)`, the create default, `SetInstanceAddress`
  clearing the two keys, the rows' fields, the launch render's `Bind`, the launcher's resolution and 30 s wait, the gateway backend
  rule. **Done when**, with the server profile id differing from the instance id: a bind write sets `Bind`, `Port`, `DynamicPort`,
  removes `Hostname`, every other byte kept; the dynamic rule's three cases (kept pool port, out-of-range port redrawn, full range
  `no-free-port` with the record unchanged); a launch digest that moves for a bind or port change and not for the flag; the
  launcher's argv for `localhost` is `--host 127.0.0.1,::1` and for `all` `--host ::` (fake interface list); a launcher with an
  interface that never gets an address exits within the bound with its line (bound shortened by the test); a create naming no
  address writes `Bind = localhost` and `DynamicPort = true`; `GatewayConfig` gives 127.0.0.1 for `all`; both transports carry
  the verb, its `As` form and the row fields.
- **BL4, the bff and the gateway listen on the set.** Both open `open_listeners`, accept from all of them, re-resolve every 10 s when
  an interface is named, log the empty and non-empty transitions; the two units gain `AF_NETLINK`; `pai web` opens the first url.
  **Done when**: with an injected interface list that changes between ticks (no sleep: a tick driven by the test), a new address
  gets a listener, a gone one's listener closes, the empty set logs once; a request reaches the service on each of two loopback
  addresses; the unit text pins `AF_NETLINK`. CI's Windows run sets the bff to `localhost` through `pai node set web-listen
  --bind localhost --port 23611` and reads it on `127.0.0.1` and `[::1]`. On this node the real move needs the user's go-ahead.
- **BL5, the bff routes and `pai`.** `GET /api/node/interfaces`, the PUT bodies, `moved_url`'s interface rule, the rows' fields,
  the `pai` flags. **Done when**: each new body reaches its verb, a mixed body is 400 `address-malformed` with the manager not called,
  `moved_url` keeps a `Host` literal that is a new address and otherwise gives the first url, the `bind-*` keys map to 422 with
  `{key, args, field}`, and the CLI's conflicts and strings lint pass.
- **BL6, the web UI** (designer's brief first): the address choice on Settings > Network's two sections and the instance page's
  Address section, the interface list with each interface's addresses and state, the Port field and, on the instance page only,
  Dynamic port; the network line and the public-address confirmation. Replaces DA4.
- **BL3d, the Windows launcher's wait** (type-checked; CI where it can): `instance_main` registers with the SCM first, then, when
  the launch's `Bind` names an interface with no address, reports `SERVICE_START_PENDING` with a rising checkpoint and a wait hint
  each second for up to 30 s, then builds the command over what exists (the same `await_addresses` and `instance_command` as
  Linux). **Done when**: a unit test drives the wait with an injected interface list and clock (no sleep) and sees a pending report
  per poll and the command built on the first address that appears; the `#[cfg(unix)]` gate stays on the pre-dispatcher wait.
- **BL5n, `pai node show` prints the choice.** A listen row with a `bind` prints `<name>  <bind> :<port>  <url>, <url>`; a row with
  no `bind` (a `Listen` literal, or the default) prints its address as today; other rows unchanged. Texts in `cli.toml` where a
  word is added. **Done when**: rows with `localhost`, `localhost, eno1` and `all` print the bind, the port and every url; a
  `legacy` row and a missing file print the address; the strings lint passes.
- **BL8b, the first-install `bff.ini` in the new form** (built 2026-12-11). The deb postinst, the rpm `%post` and the MSI's staged file write `[Bff]`,
  `Bind = localhost`, `Port = 23601` (the port from `bff_cfg::INSTALL_LISTEN`, so one constant stays the source). **Done when**:
  the xtask tests pin the three texts, and `bff_cfg::parse_bind` of the staged text gives localhost on 23601; the noclobber and the
  first-install-only conditions are unchanged (an upgrade's `Listen` is still the conversion's).
- **BL7 (later, not needed now): `bindMoved`** on an instance row when its running argv's `--host` differs from today's resolution.
- **BL8, docs**: `crates/README.md` (the keys, verbs and units), `crates/bff/README.md`, `fe/briefs/api-contract.md`, the
  packaging page (the first-install `bff.ini`). Replaces DA5.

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
5. **Dynamic port's reach.** (a) Instances only (the coordinator's reading); (b) also the web UI and the gateway, which would need a
   pool of their own.
6. **The "default" checkbox.** (a) Replaced: the address choice and Dynamic port are two controls, a new instance created with
   localhost and Dynamic port ticked; (b) a single "default" box kept, setting both at once.
7. **Windows interface identity.** (a) The adapter's friendly name, as shown (a rename reads as an unknown interface); (b) the
   adapter GUID stored, the friendly name shown.

## Removing pai-config (user, 2026-11-26/27): accepted (user, 2026-11-27); built 2026-11-29, GR4 and GR5 waiting for the user's Windows and macOS CI runs

The requirement (user, relayed 2026-11-26, narrowed 2026-11-27): the native GUI `pai-config` is
deprecated and removed from every OS in 2.99.1. The release follows Linux first and Windows second.
macOS is an advanced placeholder: after the removal it keeps only `pai`, which still runs llama-server
itself there over per-user files, until the manager and bff port lands. The port is sketched at the
end of this section and blocks no release.

### What exists (checked 2026-11-29, after GR1 to GR5)

- **Workspace**: `crates/config` is deleted and Slint is out of the workspace (GR3). Every crate's
  source map and conventions live in `crates/README.md` (GR1).
- **Strings**: `en_US.toml` and `Reader::Gui` are gone; every remaining reader fills `cli.toml`
  (GR2, after GR3).
- **`pai`**: removes the stale start-at-login entries that name `pai-config` and opens the web UI
  with `pai web` (GR2b).
- **Packages**: no `-config` package on any OS. Linux `-core` carries `Conflicts` and `Replaces`
  (deb) and `Obsoletes` (rpm) on `private-ai-framework-config` (GR3). The framework MSI carries no
  `pai-config.exe`, and its Start Menu shortcut runs `pai.exe web` minimized (GR4). The macOS `.pkg`
  set has no `-config` receipt (GR5). GR4 and GR5 pass their text checks on Linux; their CI runs
  (Windows install, repair, uninstall; macOS reinstall) wait for the user.
- **The icon**: `resources/llama.ico` is generated by xtask for both MSIs.
- **What was there before** (2026-11-27): the crate with the tray and the Slint e2e tests,
  `en_US.toml` shipped with the GUI component, four binaries in `configurator.rs`, the MSI's
  `pai-config.exe` and shortcut feature, and a macOS CI that restored a removed `pai-config`.
- **Leftovers** (docs agent, 2026-11-29): GR7 below.

### Decisions (user, 2026-11-27)

The user accepted the removal and answered the three questions: `pai` removes the stale start-at-login
entries it can see; the Windows Start Menu opens the web UI at the bff's configured address; the user
starts the Windows and macOS CI runs for GR4 and GR5.

- **The Start Menu shortcut** targets `pai.exe web` (`Show="minimized"`, so the console never covers
  the desktop). The MSI does not learn the address: an address read at install (an `IniFileSearch`
  of `bff.ini`) goes stale when an administrator changes `[Bff] Listen`, and a wildcard host
  (`0.0.0.0`, `[::]`) is no address a browser should open. `pai web` reads `[Bff] Listen` from the
  framework's `bff.ini` at each click (`bff_cfg::listen`). The default is `127.0.0.1:8590`, and a
  wildcard host becomes loopback with the same port. It opens `http://<address>/` with the system's
  handler (`ShellExecuteW` on Windows, `xdg-open` on Linux), so the same command serves Linux too.

- **What `pai-app` keeps**: what `pai` reads (`model_profiles`, `server_control`, `migration` and the
  import, `bench`, `settings`, and whatever else a reference audit finds); everything only the GUI
  reads goes. On macOS `pai` keeps its own llama-server path untouched.
- **Strings**: every `en_US.toml` key a non-GUI reader fills moves to `cli.toml`; then
  `en_US.toml`, its shipped copy, `Reader::Gui` and the AGENTS.md em-dash exception (`gpu_split.rs`,
  `components.slint`, `binding_lint.rs`) go.
- **The icon**: generated by xtask (the same script, `resources/generate-llama-ico.mjs`) before the
  crate goes, since both MSIs still need it.
- **Upgrades remove the old GUI**:
  - Linux: `-config` is no longer built; `-core` gains `Conflicts:` plus `Replaces:` (deb) and
    `Obsoletes:` (rpm) on `private-ai-framework-config`, so the package manager removes it (Debian
    Policy 7.4 and 7.6, https://www.debian.org/doc/debian-policy/ch-relationships.html; RPM
    dependencies, https://rpm-software-management.github.io/rpm/manual/dependencies.html).
  - Windows: MajorUpgrade removes the previous version's files first, so the new MSI simply
    carries no `pai-config.exe` and no shortcut feature.
- **Start-at-login entries left behind**: `pai` removes the ones it can see (user, 2026-11-27): at
  each start, the running user's `~/.config/autostart/org.privateai.Config.desktop` (under
  `$XDG_CONFIG_HOME` when set) on Linux, and the HKCU Run value `org.privateai.Config` on Windows.
  Each is removed only when it names `pai-config`. A missing entry or a failed removal is silent and
  never stops the command. Other users' entries stay until they run `pai`; the release notes say so.

### Slices (smallest first; L = checked on Linux, W = Windows CI, C = macOS CI)

1. **GR1** (L, docs agent and xtask): move the crate source map and conventions from
   `crates/config/README.md` to `crates/README.md`; move the icon generation into xtask. Done when:
   `xtask build framework` regenerates a missing `llama.ico` with no `crates/config`, and the map is
   in its new place.
2. **GR2** (L, `pai-core`, `pai-app`, `pai-cli`): the reference audit. GUI-only modules out of
   `pai-app`, the shared keys moved to `cli.toml`, `en_US.toml` and `Reader::Gui` out of `pai-core`.
   **Order amended (architect, 2026-11-29): GR2 lands after GR3**, so nothing is moved into
   `crates/config` only to be deleted, and no slice leaves a crate that does not build. GR2 then
   deletes rather than moves: `pai_app::kv_cache` and `pai_app::tensor_picker` (used only by
   `crates/config`), and whatever else the audit finds with no reader left (`arch_tables` and
   `integrations` stay: `gguf.rs` and `model_profiles.rs` use them); the `en_US.toml` keys still
   filled by `pai-core` (`checks.rs`, the client's error texts), `pai-app` and `pai-cli` move to
   `cli.toml`; `Reader::Gui` and its default in `strings.rs` go, the default reader becoming
   `Reader::Cli`; the `app_split_lint` and `ui_bindings` tests went with `crates/config` in GR3.
   GR2b is independent of both and can land any time.
   Done when: `pai-app`, `pai-cli`, `pai-core`, `pai-manager` and `pai-bff` build and their tests pass
   with no `en_US.toml`; the strings tests pin that every key a remaining reader fills is in
   `cli.toml`.
   - **GR2b** (L, `pai-cli`, test first): the stale-entry removal above and `pai web`. The tests
     redirect the data tree (`PRIVATE_AI_DATA_ROOT`, `XDG_CONFIG_HOME`) and put the registry behind a
     seam. Done when:
     - an autostart file naming `pai-config` is removed, one naming anything else is kept, and a
       missing one is silent;
     - the Windows path is type-checked with its seam tested;
     - `pai web`'s address is pinned for the default, a set `Listen`, `0.0.0.0:p` and `[::]:p`, with
       the opener behind a seam.
3. **GR3** (L, workspace and xtask Linux): `crates/config` and Slint out of the workspace;
   `Component::Config` out; `configurator.rs` builds three binaries; the Linux packages without
   `-config`, `-core` with the relations above; `names_lint`, `licenses` and the package tests
   updated. Done when: the xtask tests pin the three binaries, the absent package and the relations,
   and xtask still compiles for every OS (`cargo check -p xtask --target x86_64-pc-windows-gnu` and,
   where the target is installed, `--target aarch64-apple-darwin`): Windows and macOS **packaging**
   may still expect the GUI until GR4 and GR5 (no release is cut before GR6), but no OS may lose
   `xtask build` (review 2026-11-29).
   The coordinator's deploy then installs the core, bff and cli packages only. **Real-machine
   check** on this machine at that deploy: the old `-config` package is removed by the upgrade.
4. **GR4** (L then W, xtask Windows and the MSI): the `pai-config.exe` file and the dialog text out of
   `private-ai-framework.wxs`; the Start Menu shortcut kept, now targeting `[BINFOLDER]pai.exe` with
   `Arguments="web"` and `Show="minimized"`, named for the web UI; the MSI text tests and
   `two_installers` updated. Done when: the MSI text and type checks pass on Linux, and the Windows
   CI's silent install, repair and uninstall pass (the user starts the run).
5. **GR5** (L then C, xtask macOS): the `-config` component out of the `.pkg` set (three receipts),
   `ci_macos.rs` and `installers-macos.yml` checking that a reinstall restores `pai` instead of
   `pai-config`. Done when: the text tests pass on Linux and the macOS CI run is green (the user
   starts it).
6. **GR6** (docs agent): AGENTS.md (overview, map, Commands: `pai-config` no longer a crate, the
   Slint debug-info and Windows-check notes), `docs/build-*.md`, `docs/build-macos.md`, the release
   skill's package list, the playbooks' GUI notes, and the release notes line about the
   start-at-login entries.

7. **GR7** (architect, 2026-11-29: the leftovers the docs agent found).
   - **GR7a** (L, `pai-core`, `pai-app`, `pai-cli`, test first): no code names `pai-config` any
     more. The `models.ini` section headers name `pai` (the pin
     `the_written_headers_name_pai_config` rewritten; a header is a comment, so no render changes);
     `ControlCmd::StopAndClose`, `gui_close.rs` and `server-stopped-gui-closed` go (nothing to
     close); `hf_fit.rs`'s user agent becomes `pai/<version>`; `cli.rs`'s help says `pai`;
     `checks.rs`'s comments stop citing `server_form`. The dead code goes with them:
     `server_control::toggle_boot`, `migration::import_offered`, `startup::set_enabled` and
     `repair_entry`, and the hwmon sampler, each once a search shows no caller. Done when: a test
     pins that no source file under `crates/` names `pai-config` outside the stale-entry removal and
     its tests, and every crate's tests pass.
   - **GR7b** (L then W, xtask Windows): `rustflags = ["-Clink-arg=/force:multiple"]` and its comment
     leave the generated `.cargo/config.toml`: the duplicate ICU came from Slint's Skia, now gone.
     Done when: the generated-text test shows no `/force:multiple`, and the Windows CI build and
     tests pass without it (the user starts the run).
   - **GR7c** (docs agent): the five unreferenced screenshots under `docs/assets/screenshots/` go.

GR1 and GR2 could run beside the instance profile slices; GR3 followed IP7, so the CLI held the
instance profile commands before the GUI went.

### Sketch: the manager and the bff on macOS (Proposed, not accepted; no slices in the release order)

A placeholder for later, nothing scheduled:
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

## Isolated data-root tests (TS2, decided 2026-11-28, test-only): built 2026-11-28

**The problem.** The data root is the process-wide environment variable `PRIVATE_AI_DATA_ROOT`, set
by `paths::redirect_for_tests` (`crates/core/src/paths.rs` 800). Every path function reads it on
each call. So every phase that redirects runs inside one `data_root_e2e` test per crate (pai-core,
pai-app, pai-cli, and pai-manager with 82 phases): the phases run in sequence, stop at the first
failure, and take minutes.

**The options.**
- **(a) Thread a `Paths` value** through `Manager`, the D-Bus and pipe servers and the core paths
  API. Large production churn across `service.rs`, `dbus.rs`, `pipe.rs` and `paths.rs`, the files
  IP4, IP3c's fixes and GR are changing now. A missed call site silently reads the real tree.
  Rejected for now.
- (a') A thread-local root. The manager's work also runs on threads it does not own (zbus's
  executor, the `blocking` pool, spawned workers), where a thread-local is unset and the real root
  would be read. Rejected as unsafe.
- (b) cargo-nextest, one process per test. It is not installed, and `cargo test --workspace` is the
  user's command (AGENTS.md "Commands"). Rejected as a requirement; it can still be used, since (c)
  works under it.
- **(c) Chosen: each phase is its own `#[test]` that re-runs itself in a child process.** The parent
  test spawns `std::env::current_exe()` with `--exact <its test path> --nocapture` and a marker
  variable. The child, seeing the marker, sets the redirect and runs the body. libtest runs the
  parents in parallel, so the phases run in parallel, each in its own process with its own global
  root, under plain `cargo test`. pai-core already does this for `real_paths_follow_the_new_names`
  (`crates/core/src/tests/mod.rs` 44). No production code changes.

**The helper** lives in `pai-core`'s `test-support` feature, one function shaped like
`isolated(test_path, body)`:
- In the child (marker equal to `test_path`): make a tempdir, call `redirect_for_tests`, run `body`.
- In the parent: spawn the child, forward its output, and fail unless it exited 0 **and** its
  output reports exactly one test passed. A mistyped path makes libtest run 0 tests and exit 0,
  which must fail, not pass.

**Slices (the tester's):**
1. **TS2a** (`pai-core` test-support): the helper and its own tests. A passing body passes; a
   panicking body fails the parent with the child's message; a wrong test path fails ("0 tests");
   each child gets a different root.
2. **TS2b** (`pai-manager`): `data_root_e2e`'s 82 phases become 82 `#[test]`s through the helper,
   unchanged bodies. Done when: the test count goes up by 81 with no assertion changed; each phase
   runs alone (`cargo test -p pai-manager <phase>`); the wall time of the crate's tests is measured
   before and after.
3. **TS2c**: the same for pai-core's, pai-app's and pai-cli's `data_root_e2e`.

**Built (2026-11-28).** TS2a, then TS2a2 (ba5311ca: a 120 s bound on the child, its whole process
group killed when it runs over); TS2b (0d890104: the manager's 93 phases, not 82, as tests, its lib
suite from 7 min 39 s to 4.1 s); TS2c (2c064a52: pai-core, pai-app and pai-cli, one pai-cli phase
body moved to its own file because it overflowed the child's stack).

A phase that still fails intermittently alone (the `Err(Unavailable)` seen near `dbus_client.rs`
774) is a timing defect of that phase, to be fixed in its own right. Isolation removes only the
interference between phases.

## The gateway (R11, `PLAN.md` step 10 item 14 "The router"): designed 2026-12-03, revised the same day, GW1 to GW4b built 2026-12-03, enabled and running on this node since 2026-12-10, GW4m onward not built; the queue for a place (GQ1) designed 2026-12-11, not built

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

### What exists

- The bff writes no file and may name a signed-in user to the manager (the `As` methods): the new service takes none of this and shares no account with it.
- The manager answers `ListInstances` and `Status` to any local caller on D-Bus without authorization; on
  Windows its pipe admits SYSTEM, Administrators, interactive users and the bff's SID only (`PIPE_SDDL`).
- Every framework package but `-core` requires `-core`, and a program's texts are read from its
  `cli.toml` at run time (`strings.rs` 61; one file per `strings::Reader`).
- Each instance is a router over its rendered `models@<id>.ini`. No launch passes `--api-key` or
  `--cors-origins` (`pai_core::launch::server_args`), so CORS is `*` (`common/common.h` 678) and **an instance's
  port asks nobody who they are**: on this node both instances listen on `0.0.0.0`.
- The router picks the model by the body's `model` (`proxy_post`, `server-models.cpp` 2165), an alias
  resolved first. An unknown one is 400 (`router_validate_model`, 2029). Unloaded, it is loaded and the request waits
  (`ensure_model_ready`, 1591), evicting idle models past `--models-max`, unless autoload is off at launch or by
  the query `?autoload=false` (`is_autoload`, 2048): then 400 `model is not loaded`.
- `GET /models` answers per model `id`, `aliases`, `source` (`preset`, `models_dir`, `cache`) and
  `status.value` (`unloaded`, `loading`, `loaded`, `sleeping`, ...: `server-models.h` 52-72), and also the child's
  argv and preset text, paths included (`get_router_models`, 2214-2260). With the models folder as
  `LLAMA_CACHE` it lists cached files no profile names. It starts nothing.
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
- A router answers `GET /v1/models` with the same handler as `/models` (`server.cpp` 181, 550), so one path reads
  a router (rows with `status` and `source`) and any OpenAI-compatible server (rows without).
- The prompt cache is the instance's own: the slot whose prompt is most similar is chosen
  (`--slot-prompt-similarity`, `server-slot-sched.cpp` 371-420), idle slots kept in RAM (`--cache-ram`). A conversation moved to
  another backend is processed again from its first token.

### The service

| Option | For | Against |
| --- | --- | --- |
| **A. Its own binary `pai-gateway`, crate `crates/gateway`, over `pai-core` (recommended)** | The process that faces clients links only what it uses; installable alone | One more binary and package |
| B. A role of `pai-bff` | No new crate (axum is there) | Brings the web UI and the `As` client code; the package is tied to `-core` |
| C. A role of `pai-manager`, as the director | The precedent | Puts an HTTP client and later TLS in the binary that runs as root; needs `-core` on a pure balancer machine |

The director chose a role because it shares the manager's protocol and checks; the gateway shares neither.

- **Package** `private-ai-framework-gateway`, at the framework's version, requiring no other package. It carries the binary
  (`/usr/libexec/private-ai/pai-gateway`, beside the manager's and the bff's: a service, not a command), `private-ai-gateway.service`, its sysusers entry and `gateway.ini`. Its texts are in `crates/core/strings/cli.toml`, the one strings file, which `pai-core` embeds in the binary. So it installs on a machine with no manager, engine or bff; there it
  works only with the director (step 14). Until then the package is useful only beside `-core`, which is not a package relation.
- **No D-Bus policy of its own**: the bus lets everyone call `org.privateai.Manager1` and the manager decides, and for `GatewayConfig` it compares the caller's uid (`is_gateway`) before any file is read. A policy for the account would be a second place for one rule, in a package that installs without the bus name.
- **Scriptlets**: nothing enables or starts it; an upgrade is `try-restart` (a stopped one stays stopped); a removal stops **and disables** it, so a package removed and installed again is off.
- **Identity**: the system user `private-ai-gateway`, in no other group, the bff unit's hardening, no capability (so a port of 1024 or
  more). It writes no file and reads one. Shipped disabled: nothing opens on install or upgrade. `Listen` defaults to
  `127.0.0.1:23600`; an invalid one stops the service with an error.
- **Bootstrap** `/etc/private-ai/gateway.ini` (root, 0644, kept on upgrade): `[Gateway]` `Listen` and `Source` (`manager`, the default when
  absent; `director` is refused until step 14, which adds its address), BL1's `Bind` and `Port`, and GQ2's `InFlight`, `QueueLength`, `QueueWait` and `BodySize` ("Waiting for a place"). Nothing else. Any other value stops the service with an error.
- Where the gateway's package is on a manager's machine, the manager's address check (`check_binding`, `proposed_port`) also
  judges `gateway.ini`'s `Listen`, beside the web service's, in both places: so a create, `SetInstanceAddress` and the save of a server file all meet it (`check_binding`'s three callers), refused as `AddressInUse` naming `private-ai-gateway`. No file (the package is not installed) holds nothing, 23600 included; a file with no `Listen` holds 23600;
  one that cannot be read or parsed holds nothing, as `bff_cfg::listen_at`. The unit enabled or not is not asked.
- At a stop it stops accepting, gives open requests 5 s and drops them: "The listener".
- **The unit**: `Restart=on-failure`, `RestartSec=5`, `StartLimitIntervalSec=120`, `StartLimitBurst=12`, `Wants=` and `After=network-online.target`. Exit 1 is therefore retried for about a minute, which a LAN address or a port that frees late needs, then the unit is `failed` with one
  `config` line a try; a refused file takes the same road (no second exit code for it). After a fix: `systemctl reset-failed private-ai-gateway`, then start (systemd.unit(5), systemd.service(5)).
- A `gateway.ini` it refuses or cannot read, and a `Listen` it cannot bind, are exit code 1 and one line `{"event":"config","error"}`, its text from `cli.toml`, naming the section or key (or the address that did not bind), never another value of the file. No file is the defaults.
- The service is restarted by its own package's upgrade only, so a deploy of
  the other packages no longer cuts generations.
- **Step 14**: the gateway is the data path, the director the control path: "Where its configuration comes from".

### Where its configuration comes from

One answer, the same from both sources: `{revision, keys: [{id, sha256}], keyless, options, backends: [{name, address, state, group, startable, models: [{name, profile}]}]}`.
`profile` is an **opaque token the gateway compares for equality only**: that is what keeps the cross-node question out of it.

**One node: the manager.** A new read `GatewayConfig()`, pulled each 5 s (a D-Bus call, a pipe call on Windows).
- **Identity**: `Authority::is_gateway`, as `is_bff`: the caller's uid is `private-ai-gateway`'s (`is_bff_uid`'s rule, an unknown uid is nobody), on Windows the
  token's SID equal to the constant of `NT SERVICE\private-ai-gateway`, as `BFF_SID`: `S-1-5-80-2204959170-1039471563-1536988270-1261409399-75162194` (SHA-1 of the upper-case name in UTF-16, the rule that gives `BFF_SID`; check with `sc showsid private-ai-gateway`). The pipe's SDDL gains it in GW8. Anyone else is `NotAuthorized`, the bff included; the gateway's account may call only this and
  `EngineSync` (GW6). A compromised gateway therefore reads hashes, addresses and names, asks for marked instances under the manager's own rules, and names no user. The refusal is explicit and in
  one rule, `is_gateway` is `NotAuthorized` first thing in `authorize` and `authorize_quietly`, before polkit or the token is asked, so adding the account to `pai` by mistake opens nothing; a call naming a principal is refused already (`is_bff`). Reads with no gate (`ListInstances`, `Status`, `Version`, the open files) stay
  open to it as to any local account.
- **Content**, built by the manager per call: the key hashes; each instance, running or not, with its `state` (`running`, `starting`, `stopping`, `stopped`, `failed`), group and startable mark (`<engine>-<id>`; first `Hostname` entry, wildcard or blank the loopback of its
  family; `Port`) with the model names and profile ids of its render, from `models@<id>.ini` against the pool's names. `profile` is the model profile's generated
  id: two instances of a node serving one profile balance, whatever their entries (placement) are. A name the render holds and the pool no longer does has no row.
- **What cannot be read** (GW2b2): a record that does not parse, 65 keys included, is an answer with `keys: []` and one log line when it begins: the manager writes it atomically, so it is no transient
  state, and the gateway's last good answer must not keep a key someone removed by hand. A record that is not there is no keys. An **I/O error** on it, or on `instances.ini`, `models.ini` or `instance-profiles.ini`, fails the call, and the last
  good answer stays (no key can be deleted meanwhile either). One instance never fails the call: no render or an unreadable one is a row with no models; an address that does not resolve, or a state the service manager cannot give, is no row. Names resolve with no lock held.
- **At most 512 KiB** of JSON: half the pipe's frame (`MAX_FRAME`, 1 MiB). Rows in id order; the first that does not fit and those after it are left out, with a log line when it begins. Keys are never left out (64 at most), so revoking always works.
- **A row is named `llama.cpp-<id>` and carries no label**: the id is in the name and never changes, while a label does and would start a new metrics series and break a log search. Whoever shows it joins the label by id.
- `options` is empty at first; GW9's trusted proxies are its first key, in the manager's record beside the keys.

**The pull** (GW3b): on a blocking thread, so a slow manager delays no request and no probe. **At most one in flight**: a tick while one runs starts none, so answers are applied in order. Past **5 s** it is noted `no reply` and goes on;
its **late answer is applied** (nothing newer exists, and the next tick replaces it). A call that never returns stops the pulls, and the last good answer stays: the manager's end ends it, the bus or the pipe answering an error. The connection is made at the first pull, not at the start
(a manager that is down does not stop the gateway), and **dropped after any failed call**, so the next pull connects anew. An applied answer's new or reset rows are probed at once.

**Pull, not push**: the gateway holds no listener but the client one, a source that restarts needs no list of gateways, and 5 s is enough for a revoked key.

**The last good answer** is kept in memory while the source does not answer, with no limit, and the failure is one log line. Probes still drop dead backends; a
key cannot be deleted while the manager is down, because the manager deletes it. No answer since the start: 503 for everyone (fails closed). Not written to disk:
the manager is on the same machine. An answer that does not parse, or holds an unparsable hash or address, is no answer: the last good one stays.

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

**Who writes what.** Keys belong to the source. Manager: `gateway-keys.ini` in the framework's config folder, root only (0600; SYSTEM and
Administrators), atomic, under `writing`; verbs `CreateApiKey(name)` (the key once), `ListApiKeys()` (no hash), `DeleteApiKey(id)`, guarded by `configure`, so members of `pai`, each with
its `As` form (GW10's page); `pai key create <name> | list | delete <id>`. The manager draws the key; records and logs name the id alone. `CreatedBy` is the
caller's account name, or the principal of an `As` call: it is verified, no longer informational. With the director, its own record and the same command on its machine.

**The table and health.** Each backend's `GET /v1/models` every 10 s, 2 s bound, 1 MiB, for liveness and the load state: a row counts when the source's answer names it for that backend **and** the
backend lists it (`source` `preset`), so a renamed or not yet reloaded model is not routed to. Up at the first answer, down at 2 failed probes or at once on a refused connection; one log line per change.
- Only the state `running` is probed and routed to (`starting`, `stopping`, `stopped` and `failed` are not): a row that leaves it loses its health at once. A stopped one's names come from its render alone.
- Health is keyed by the backend's name and holds the address it was measured at: an answer with another address, or a row gone or no longer `running`, resets it to unknown (not routed to), and a probe in flight for
  the old address is discarded. A row new or reset is probed at once, not at the next 10 s.
- Match: `model` exactly a listed name (no aliases: the source names one). None: 404 `model_not_found`; listed and every backend down and none startable: 503.
- Listed: the names of running instances and of stopped **startable** ones.
- `GET /v1/models`: each listed name once, sorted, `{id, object: "model", created: 0, owned_by: "private-ai"}`. Built, never relayed: argv and paths stay inside.
- Loading a model in a running instance stays the instance's (autoload). Starting a stopped one: "Switching engines". Later engines: the backend's row gains what its probe needs.
- Nothing a client sends selects a host, and no redirect is followed: no SSRF. **Loop guard**: it sends `X-Private-AI-Gateway: 1` and answers 508 to a request that carries it.
- Port squatting: after a stop a local process may take the port and read a prompt, up to 5 s with the source up; accepted, the port being open to local users anyway.

### Balancing

The workload is conversations whose context grows slowly: the prompt cache is worth more than an even load, since moving a long
conversation costs a whole prefill. So **sticky by conversation, least in flight for a new one**.

| Policy | Verdict |
| --- | --- |
| Round robin, or least in flight for each request | Loses the prompt cache at each turn: rejected for chat, right for embeddings and rerank |
| Fixed order (loaded, then lowest name) | Keeps the cache, never uses the second server |
| **Conversation affinity, then least in flight (recommended)** | Keeps the cache; a long conversation can queue behind another on its backend while one is idle, accepted: a wait is usually shorter than the prefill, and nothing measured says otherwise yet |

- **Candidates** are the healthy backends whose token for the name is one and the same.
- **Choice** (GW4a; the probe keeps each row's `status` word) for a new conversation: the model `loaded` or `sleeping` first, then `loading`, then the rest; within these the fewest requests
  this gateway has in flight there; then the backend that served longest ago (so even idle servers share), then the name.
- **The conversation's key** (GW5): a SipHash of the API key's id, the model, and the raw bytes of `messages` up to and including the first
  `user` one (`prompt`'s first 1 KiB on `/v1/completions`; `input` likewise, a list's first element, on `/v1/responses`), with a random
  per-process key. The history only grows, so each turn gives the same value; a client that compacts its history starts a new one, whose cache is
  lost anyway. Held in memory only: 4096 entries, the oldest dropped, 1 h idle. Never logged.
- A sticky backend that is down or no longer lists the model: a new choice, which sticks.
- **Failover, once, and only before any byte reached the client**: on a failed connect, a connection lost before the response
  headers, or a 502 or 503 answer. Not on a timeout, 429, another status or anything after the first byte. A lost
  connection may have computed for nothing; a completion has no other effect. The retry goes to a backend not tried yet, **of the profile the first choice had**, even if the answer changed meanwhile. A 502 or 503 is not a health signal.
  **With no other backend to try** (the usual node has one), or at the second try, a 502 or 503 the backend answered is **relayed as it is**, `Retry-After` included: it says why ("Loading model"), and ours would hide it. Our 502 is for a connection that failed or was lost, or a head that is no final answer (a 1xx, `101` included: `upstream_failed`). Nothing left after a
  first try is never 404 or `model_unavailable`, even if the row went meanwhile. A **refused connect takes the backend down at once**, as a refused probe does (same address and generation), so the next request does not meet it.

### Switching engines (user, 2026-12-03): the manager decides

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
  (`profile_ids::check_name`): trimmed, 1 to 64 characters, no control character, `;` or `#`; blank refused; names need not be unique. A blank `Listen` is refused, as `[Bff] Listen`.
- A wrong, missing or unknown key is one 401; no lockout against a 2^256 guess. No cookie, no CORS header, `OPTIONS` 405 (after the key); no `Host` guard, there being no ambient authority.

### No key, no header (user, 2026-12-11): designed 2026-12-11, not built

**User, 2026-12-11:** "remove the mandatory header when no key is set". While the node has **no gateway key**, the routes that need a key answer without one;
once one key exists, every request needs a valid key, as above. Read at c1cbf4d7: `crates/gateway/src/{auth.rs,router.rs,state.rs,lib.rs}`, `crates/manager/src/manager/{gateway.rs,api_keys.rs}`,
`crates/core/src/client.rs` (`GatewayConfig`, `gateway_config_json`, `gateway_config_of`, `GatewayUnit`). Keeps the record, the verbs, the pull, the transports and the error shape; changes one field of two answers and one check of the router.

**Fail closed: the manager says "read, zero keys" in so many words.** Today `keys: []` means three things: no record, a record with no section, and a record that does not
parse (`gateway_keys`, GW2b2). Only the first two may open. So:
- `GatewayConfig` gains a top-level **`keyless`** (bool), in the JSON beside `keys`, in the revision's hash and the 512 KiB bound like every field. The manager sets it `true` only when `read_records` gives `Ok` with
  no record (the file absent, or parsed with no section). A record that does not parse, or is not UTF-8, or is over its size, stays `keys: []` with `keyless: false`: closed, as today, with its one log line. An I/O error still fails the call.
- `gateway_config_of` reads `keyless` as optional: **absent is `false`**, a value that is not a bool is no answer. An older manager therefore closes a new gateway (zero keys, nobody, today's behaviour), and a new manager's field is ignored by an older gateway (today's behaviour). Both skews fail closed, so the gate needs no version handshake.
- The gateway's `Answer::from_config` takes `keyless` and refuses an answer with `keyless: true` and a key (no answer, the last good one stays): a contradiction is not read as either.
- **Transport**: the same path as every field of the answer: the gateway's pull of `GatewayConfig()` each 5 s, the JSON text over D-Bus (`org.privateai.Manager1`) and over the pipe on Windows; no new method, no push. **PROTOCOL** stays 11:
  an additive reply field, and 11 (BLs4, f9cd3213, 2026-12-11) is in no release yet (2.99.4 is 2026-12-09), the precedent of GW2b ("no release has it, so not raised again"); the comment above `PROTOCOL` in `manager/pipe.rs` gains the field.
- **What stays as it was**: no answer since the start is 503 for every request, keyless or not; a failed pull keeps the last good answer, **its `keyless` included**. That does not open anything: the last good answer
  said "no key" from a record the manager read, and a key is created only by the manager (`CreateApiKey`), which the gateway sees at its next good pull. The one gap, a key written into the record by hand while the manager cannot read it, is the
  gap a deleted key already has. Dropping `keyless` on a failed pull was weighed: every manager restart (each deploy here) would then answer 401 to every keyless client for up to 5 s, for no key that exists.
- **The 5 s window**, both ways: after the first key is created the gateway answers without a key until its next pull (at most 5 s plus a pull); after the last key is deleted, requests without a key are 401 for as long. The window of "A deleted key dies within 5 s".

**A request while the node has no key** is not authenticated at all: `Authorization` and `X-Api-Key` are **not read** (a key, a malformed one, a repeated header, all pass), and are still never sent upstream (the relay's header list).
A client configured with a key that was since deleted keeps working. While there are keys, nothing changes: no key, a malformed, wrong, deleted or repeated one is the one 401 with `WWW-Authenticate: Bearer`.
- **Order of the checks**: unchanged but for the key step, which is skipped when the installed answer is keyless: 431; `GET /health`; no answer yet 503; key 401 (**only when the answer is not keyless**); loop guard 508; route 404, method 405; a place, else the queue, 429 when it is full or the wait ends (GQ1); body; model.
  Keyless, an unknown route without a key is 404 and `OPTIONS` is 405: the routes are learned, as they are from any llama-server.
- The same rule covers every route that needs a key, `GET /metrics` included when GW4m builds it: one rule, no second switch.

**The `key` after the check** (`RequestLine.key`, `line.rs`): `None` for a keyless request, so the log line has **no `key` field** ("unknown fields absent"), as a 401 line has none today. No synthetic id (`anonymous`, `-`) is drawn: a later per-key feature (GW5's
affinity scope, quotas, a per-key metric) treats `None` as one anonymous caller, and an absent id cannot collide with a key's or be mistaken for one in a log search. Metrics carry no key id already.

**Telling the user** (requirements for the designer and the CLI, not wording). The state that needs telling is **open to the network**: the gateway enabled, the node with no key, and at least one address it listens on not a loopback one (`Bind = all`, an interface, a LAN address; `IpAddr::is_loopback` false, the wildcard included). Keyless on loopback only is not warned: any local user reaches the instances' own ports without a key anyway ("Trust boundaries").
- **One fact, computed by the manager**: `NodeSettings`' `gateway` object (`GatewayUnit`) gains **`open`**: `"no"` (a key exists, the record does not parse, or the gateway is not installed), `"loopback"` (no key, every effective address of `gateway.listen` loopback) or `"network"` (no key, any other address, **or a listen the manager cannot resolve**: unknown errs toward the warning). It uses the same keyless rule as `GatewayConfig` (one function), so the page and the command never disagree with what the gateway enforces. `NodeSettings` asks no right; "this node has no key" is nothing a local user cannot learn by sending a request to the port.
- **Settings > Gateway** shows, while `open` is `"network"` and the unit is enabled, a persistent warning beside the switch and the address section: anyone who reaches the address uses every model with no key; the two ways out, create a key (the keys card, on the same page) or listen on loopback. It goes away by itself when either is done. While `"loopback"`, the page says requests need no key, without alarm. The keys card's delete of the **last** key says, in its confirmation, that the gateway will then answer without a key (and to whom: the network when `open` would become `"network"`).
- **`pai`**: `pai gateway on`, `pai key delete <id>` and `pai node set gateway.listen` print the same warning, once, after their own line, when the state they leave is `"network"` with the unit enabled (read back from the same `NodeSettings` the command already reads, `cli.rs` `run_gateway`); `pai node show` prints `open` on its gateway line. Texts in `cli.toml` and `en_US.json`.
- **Logging**: the **gateway** logs it, being the one that enforces it: one line when the mode of the installed answer changes, the first answer included, `{"event":"auth","mode":"keys"|"open"}`; its start line already names the addresses it listens on. The **manager** adds no line: computing the answer each 5 s it would only repeat the gateway's, and the act that opens it (the delete of the last key) is already in its action record with `CreatedBy`'s rule (the caller or the principal).

**What an attacker on each side can do.** On the network, while the node has no key and the gateway is not on loopback: everything a key holder can (every model, autoload evictions, switching marked instances, 32 places), with no record of who; that is the user's choice and the reason for the warning. With keys: as before. A local user who could write the record could open the gateway by emptying it, but the record is root only (0600; SYSTEM and Administrators), so that user is already root. A compromised manager could answer `keyless`; it can already answer any hash. Nothing a client sends can make an answer keyless.

**Slices (each test first; the gateway's behaviour lands last, so the node never opens before the warning exists).** This node runs the gateway enabled on `Bind = all`: whether its record holds a key is not known to the architect (the file is root only); the coordinator checks `pai key list` before NK5's deploy.
- **NK1, `keyless` in `GatewayConfig`** (pai-core, pai-manager). Done when: no record and an empty record answer `keyless: true`; a record with a key, one that does not parse and one that is not UTF-8 answer `false`; a folder in the record's place fails the call; `gateway_config_of` reads an absent field as `false` and refuses a string; the field crosses D-Bus and the pipe and changes the revision.
- **NK2, `open` in `NodeSettings`** (pai-core, pai-manager, pai-bff's `/api/settings` relaying it). Done when: a key gives `"no"`; no key with `Bind = all` gives `"network"`, with `127.0.0.1` and `::1` `"loopback"`; a gateway not installed `"no"`; an unresolvable listen with no key `"network"`; an unparsable record `"no"`.
- **NK3, the CLI warning** (pai-cli). Done when: `gateway on`, `key delete` and `node set gateway.listen` print the warning exactly when the read-back is `"network"` and enabled, never otherwise; `node show` prints `open`; every text from `cli.toml`.
- **NK4, the web warning** (fe, designer's brief first). Done when: the brief's states (network and enabled, loopback, keys, the last key's delete) render as briefed, with the UX check.
- **NK5, the gateway honours `keyless`** (pai-gateway). Done when, with a stub source: a keyless answer serves `/v1/models` and a relay request with no header, with a wrong key and with a repeated header, its line with no `key`; an answer with a key is 401 without one as today; a keyless answer with a key is a bad answer and the last good stays; an answer with no `keyless` field and no keys is 401; no answer yet is 503; a failed pull keeps the keyless answer; one `auth` line per mode change. Then on this node, after the coordinator's check above: one request without a key from the LAN.
- **NK6, docs** (docs agent): `crates/README.md` "The gateway", `crates/bff/README.md`, the AGENTS.md line on the gateway, the relay's guide if it states "every request needs a key".

**Decided by the user (2026-12-11):** keyless on a non-loopback address is allowed, with the warning; deleting the last key is allowed, its confirmation saying the gateway will then answer without a key; a key sent while the node has none is ignored, the request served.

Waiting until asked: a switch to require keys with none (the gateway off is that switch), a per-address allow list, keyless only for some models.

### The relay

- **Routes** (`POST`, JSON): `/v1/chat/completions`, `/v1/completions`, `/v1/responses`, `/v1/embeddings`, `/v1/rerank`. An allow list: `/slots`, `/props`, `/tools`,
  `/cors-proxy`, `/models/load`, `/lora-adapters`, `/v1/stream`, `/v1/chat/completions/control` and the rest are 404. Later: `/v1/messages`, audio, `/v1/realtime`.
- **Body**: read whole, 32 MiB (413; GQ2's `gateway.body-size`), 60 s (408), forwarded **byte for byte**, kept for the one failover. Only spans are read (`serde_json` `raw_value`), never parsed and
  written back: `serde_json` sorts keys, and the order of a tool schema's keys reaches the prompt.
- **Headers** up: `Content-Type`, `Accept`, `Host`, `Content-Length`, the loop guard. Nothing of the client's: no key,
  cookie, `X-Conversation-Id`, `Origin`, query string. Down: status, `Content-Type`, `Retry-After`, `Cache-Control: no-store`, the body as it arrives.
- **Client**, one module for the probes (GW3) and the relay: `hyper` 1 (`client`, `http1`), `hyper-util` (`tokio`: `rt::TokioIo`) and `http-body-util`, over a `tokio` `TcpStream`: `client::conn::http1`, one connection a request, the address from the
  source, `Host` that address. All three are in the lock through axum; the `client` feature adds one small crate, `want` (and its `try-lock`). No pool, redirect, proxy variable, resolver or TLS, which `reqwest` and hyper-util's `client-legacy` would bring. axum serves, as in the bff.
- **Cancel**: the upstream connection belongs to the answer's body. hyper drops the handler or the body when the client's socket ends (`half_close` false by
  default, `hyper` 1.12.0 `server/conn/http1.rs` 260-268, `proto/h1/conn.rs` 493), which closes the upstream socket and stops the slot. A load already started goes on.
- **Limits** (choices, not measured): 32 in flight, taken after the key check and before the body; past them a request waits for a place in a FIFO queue of 256, up to 30 s, and 429 with `Retry-After: 1` only when the queue is full or the wait ends (GQ1; these three figures and the body size are `gateway.ini` settings from GQ2: "Waiting for a place"); connect 2 s; 3600 s with no byte
  from upstream (llama-server's own figure; a load and a non-streamed generation send nothing). Worst case 32 bodies of 32 MiB (GQ2: `InFlight` bodies of `BodySize`), which holds only if a body is read into **one growing buffer** (never grown past
  the limit, sized from `Content-Length` only as far as the limit and as bytes arrive): collected frames keep their own buffers and cost more.
- **The listener** (choices, not measured): `Listen` may be a LAN address, so what a host with **no key** can hold is bounded. `axum::serve` gives none of it: it sets no timer, so hyper's 30 s header timeout does not run, it
  has no cap, and its connections are tasks of their own that nothing can end. So **a serve loop of our own**, about 80 lines in one file, the router unchanged:
  - `axum::serve::Listener::accept` (it retries accept errors), then per connection `hyper::server::conn::http1` (HTTP/1 only, no upgrade) over `TokioIo`, `TokioTimer`, with the router in `TowerToHyperService` behind an `Extension(ConnectInfo(peer))` layer, in a `JoinSet`. New features only, no
    new crate: `hyper` `server`, `hyper-util` `service`.
  - **Headers and idle: 30 s, one figure.** `header_read_timeout` runs while the connection reads for a request head and has nothing left to write, the keep-alive wait included (`hyper` 1.12.0 `proto/h1/conn.rs` 224-272): a client that sends nothing, half a head, or no next request is closed. It does not run while a request is served,
    so a long generation is never cut by it. **The head is at most 64 KiB, checked in the handler**, first of all the checks: method, target and each header's name, value and 4 bytes; past it 431 in the error shape, with a log line.
    hyper's `max_buf_size` (64 KiB too) bounds the memory only and is not exact, since it counts what a read brought: past it hyper answers a bare 431 and closes, with no line. The body's 60 s is above.
  - **256 connections** (GQ1: derived, in-flight places plus queue length plus 32, so 320 by default: "Waiting for a place"), a semaphore permit taken **before** the accept: past it new ones wait in the kernel's backlog, one log line `{"event":"connections","state":"full"}` when it begins. Under systemd's usual soft limit of 1024 files with the 32 upstream and the probes. No cap per address: one
    host can fill the 256, in turns of 30 s; accepted, it blocks no answer in progress, and it goes to a later slice if a LAN needs it.
  - **The stop**: the listener is dropped, each connection gets `graceful_shutdown` (an idle one ends at once), 5 s for the `JoinSet`; then a flag is set and the set is aborted **and awaited**, so every request's guard drops while the flag is up and logs `shutdown` (`client-closed`
    otherwise), and its upstream connection closes with it. Last, the runtime's `shutdown_background`: a pull that hangs does not add to the 5 s.
  - **Write stall: 30 s, the same figure**, in an IO wrapper under `TokioIo`: a `poll_write`, `poll_write_vectored`, `poll_flush` or `poll_shutdown` that is `Pending` starts a timer, any progress clears it, its end is a `TimedOut` error that ends the connection (and with it the request, its line `client-closed`, and its upstream).
    The header timer does not cover this: a client with **no key** that pipelines requests and reads nothing stops hyper at the write, before it reads the next head, so 256 such sockets would close the gateway (`hyper` 1.12.0 `proto/h1/conn.rs` 180-190, 224-283, `dispatch.rs` 168-181, 356-388). It also bounds a relay to a client that stops reading.
  - `TCP_NODELAY` on both sides, the accepted socket and the one to the backend: a token's chunk is not held back.
  - Not covered: a client that reads a little every 30 s (no key needed; the cap is what bounds it, as for one that opens connections in turns), and one that vanishes without a FIN during a silent wait (it needs a key): its place is held until a write stalls or the 3600 s.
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
| 429 | `rate_limit_error` | `too_many_requests` (no place and the queue full), `queue_timeout` (GQ1: the wait for a place ended), `too_many_waiting` (GW7) | With `Retry-After` (`1` for the first two) |
| 502 | `server_error` | `upstream_failed` | The connection failed or was lost, no backend left to try, nothing sent yet |
| 503 | `unavailable_error` | `not_ready` (no answer from the source yet), `model_unavailable` (listed, no backend up); GW7: `engine_busy`, `engine_failed`, `engine_cooling`, `switch_timeout` | |
| 504 | `server_error` | `upstream_timeout` | 3600 s with no byte, nothing sent yet |
| 508 | `server_error` | `gateway_loop` | |

- **Order of the checks**: the head's size 431; `GET /health`; no answer from the source yet 503 for every other request; key 401 (skipped while the answer is keyless); loop guard 508; route 404, method 405; a place, else the queue (GQ1), 429 `too_many_requests` when it is full, 429 `queue_timeout` when the wait ends; body 408, 413, 400; model 404, 503.
  So an unknown route without a key is 401, and nothing about the routes is learned without one; `OPTIONS` without a key is 401 too.

### Waiting for a place (GQ1, user 2026-12-11): designed 2026-12-11, not built

**User, 2026-12-11:** Open WebUI's ingestion sent more than 50 embeddings at once and got 19 429s in 25 ms. Over the cap a request **waits in a FIFO queue, at most 256, up to 30 s each, and goes on when a place frees**; 429 only when the queue is full or the wait ends.
The same day, later: **the cap (32), the queue length (256), the wait (30 s) and the body size (32 MiB) are settings**, written only through the manager like `Bind` and `Port`; the gateway's address moves to Settings > Gateway, whose one Save writes the address and the four figures as one atomic write; a save restarts a running gateway at once; the end of the wait is its own 429 code.
Read at cd0cc56a: `crates/gateway/src/{lib.rs,router.rs,relay.rs,line.rs,listener.rs,run.rs}`, `tests/gw4_errors.rs`, `crates/core/src/{gateway_cfg.rs,node_settings.rs,client.rs}`, `crates/manager/src/manager/service.rs` (`set_node_setting`, `set_gateway_listen`, `set_engine_ports`, `node_settings`), `crates/bff/src/node.rs` (`settings_write`).

**What exists.** `Shared.places` is a `tokio::sync::Semaphore` of `Limits.in_flight` permits; the router takes one with `try_acquire_owned` after the method check and before the body, and 429s at once when there is none (`router.rs`). The permit moves into `relay::forward`, is held across the body read, the choice, the one retry and the answer, and drops with the answer's body (`Relayed._permit`). Each backend's own count (`Load.in_flight`, `balance.rs`) is a `Slot` taken when a backend is chosen, after the body: it is what balancing and a future `EngineSync` report read. The listener's 256 connections are a second semaphore taken before the accept (`listener.rs`). `Limits` is built once at the start from `Limits::DESIGN` (`run.rs` `serve_set`); `gateway.ini` gives only the address.

**The queue: where it sits.** In the router, at the place the 429 is today: after the head's size, `/health`, the answer, the key, the loop guard, the route and the method; before the body.
1. A free place: taken, the request goes on as today (no `queued_ms`).
2. None: a **ticket** from a second semaphore of `QueueLength` permits, by `try_acquire_owned`. None left: 429 `too_many_requests`, `Retry-After: 1`, outcome `refused`, as today. `QueueLength = 0` therefore is today's behaviour exactly.
3. With a ticket: `tokio::time::timeout(QueueWait, places.acquire_owned())`. The place comes: the ticket is dropped, `queued_ms` recorded, the request goes on. The wait ends: the ticket is dropped, 429 `queue_timeout`, `Retry-After: 1`, outcome `wait-timeout`, text `gateway-queue-timeout` in `cli.toml`.
- **FIFO** is tokio's: the semaphore queues waiters at the back and serves the front; a released permit goes to the front waiter, not to `try_acquire` (https://docs.rs/tokio/latest/tokio/sync/struct.Semaphore.html, "fair"; `batch_semaphore.rs` module docs), so a newcomer never passes a waiter at step 1.
- **Before the body, not after.** A waiting request holds its connection, its parsed head (64 KiB at most) and what hyper has buffered (its `max_buf_size`, 64 KiB), never its body: the worst case stays `InFlight` bodies of `BodySize`, as the relay's limit says, whatever the queue length. The body's 60 s starts with the place, so a client whose body is waiting in the socket is not timed out by the queue. Reading the body first would let a per-model queue route by `model`, at the cost of up to `QueueLength` x `BodySize` held: rejected; one queue for all models is enough until a requirement says otherwise.
- **Routing and the retry** come after the place, unchanged: a request in the queue has no model and no backend yet. The one retry runs under the place it already holds and never queues again. A request for an unknown model waits its turn and then gets its 404: accepted (the model is in the body).
- **`GET /v1/models`** takes no place and never queues, as today.

**A client that leaves while waiting.** hyper drops the handler when it sees the client's socket end ("The relay", Cancel); dropping the `acquire_owned` future removes the waiter from the queue (tokio: "Cancelling a call to `acquire_owned` makes you lose your place in the queue", the same page), and dropping the ticket frees its queue place. Its line is `client-closed`, 499. Whether hyper sees the end while it has not started reading the body was not checked; the design does not depend on it: a waiter that hyper did not see leave holds its queue place until its turn or its wait ends, and at its turn its body read fails at once (`client-closed`, the place released), so the next waiter goes on. The cost is a dead waiter's ticket for at most `QueueWait`.

**The wait and the 3600 s.** The wait does **not** count toward the first-byte limit: that timer runs per try around `client::open`, after the place (`relay.rs` `connect`), and stays so. A client's worst case is `QueueWait` + 60 s of body + 3600 s to the first byte. `ms` and `first_byte_ms` keep counting from the request's start (what the client saw), `queued_ms` beside them, so the backend's own time to the first byte is `first_byte_ms - queued_ms`. A client whose own timeout is shorter than the wait leaves, as above.

**The request log.** One new field, `queued_ms`, present only when the request waited (the place came, the wait ended or the client left while waiting); `wait-timeout` gains the queue's expiry as its second cause, `code` telling which. The 429 of a full queue is `refused` with no `queued_ms`. No log line per waiter or per queue state: the request lines carry it, and a "queue full" line would repeat the 429s (`connections` keeps its own line).

**What the in-flight counts and the manager see.** Nothing new. A waiter is at no backend: it has no `Slot`, so `Load.in_flight`, balancing, the metrics' `in_flight` gauge (GW4m) and the `in_flight` of a future `EngineSync` report count only requests that hold a place and chose a backend. A waiter is not in `wanted` either: its profile is unknown until its body is read, which is after its place. So the Switcher's drain ("none in flight there") is never held by the queue; a waiter that gets its place during a drain finds the backend `closed` and goes the switch's way. GW4m adds one gauge, `queued`, when it is built. GW7's held requests and the queue meet in one rule left to GW7 (the note in "In the gateway").

**The stop.** A waiter is a request in progress: the 5 s grace, then cut with a `shutdown` line, like the others. No 503 to the waiters at the stop: the grace is shorter than any wait.

**The connections cap follows.** With a fixed 256 connections a queue of 256 plus 32 places could never fill (each waiter and each place is one connection, HTTP/1 serving one request at a time). So `Limits.connections` is derived where `Limits` is built: `InFlight + QueueLength + 32` (the 32 for `/health`, `/v1/models` and the refusals), **320 by default, 5152 at the bounds** (1024 + 4096 + 32). The gateway's file descriptors are then at most connections + `InFlight` upstream sockets + one probe per backend + the listeners and the standard streams: about 400 by default, and at the bounds 5152 + 1024 + a few dozen, about **6250**. systemd's default soft limit is 1024 (`DefaultLimitNOFILE=` "defaults to 1024:524288", https://www.freedesktop.org/software/systemd/man/latest/systemd-system.conf.html), enough for the defaults and not for the bounds, so the gateway's unit gains **`LimitNOFILE=8192`** (systemd.exec(5); under the 524288 hard default), which covers the bounds with room. Past it an accept fails with `EMFILE`, which `axum::serve::Listener::accept` retries ("The listener"): the cap before the accept keeps the gateway under it. The unit is the `-gateway` package's (`xtask/src/linux/system_files.rs`), so it deploys with the framework, not the engine.

**The gateway's settings, one write (GQ2; user, 2026-12-11).** The cap, the queue length, the wait and today's 32 MiB body cap become settings, four new keys of `gateway.ini` `[Gateway]`; and the gateway's address (`Bind` and `Port`, today `gateway.listen` with its own Save on Settings > Network, BL2 and brief 66a) moves to Settings > Gateway, whose **one Save writes the address and the four figures together as one atomic write**: one setting, **`gateway`**.

| Field | Key | Default | Bounds | Refusal key |
| --- | --- | --- | --- | --- |
| `bind`, `port` | `Bind`, `Port` | `localhost`, 23600 | BL2's rules (`judge_listen_choice`) | BL2's (`bind-*`, `node-listen-*`, `AddressInUse`) |
| `inFlight` | `InFlight` | 32 | 1 to 1024 | `gateway-in-flight-invalid` |
| `queueLength` | `QueueLength` | 256 | 0 to 4096 (0: no queue, a 429 at once) | `gateway-queue-length-invalid` |
| `queueWait` | `QueueWait` (whole seconds) | 30 | 1 to 3600 | `gateway-queue-wait-invalid` |
| `bodySize` | `BodySize` (whole MiB) | 32 | 1 to 1024 | `gateway-body-size-invalid` |

- **Decided (user, 2026-12-11)**: the four figures are settings; **one Save on Settings > Gateway for all the gateway's settings**, the address included, which leaves Settings > Network (that page keeps the Web UI and the instances' ports); that Save is **one atomic write** of the changed keys (one manager write under the `writing` lock, one revision over the section, all or nothing on a refusal, each refusal naming its field, one restart); a save **restarts a running gateway at once**; the end of the wait is its own 429 code, `queue_timeout`; **the bounds of the table** (wider than the architect's proposal of 1 to 256, 0 to 1024, 1 to 600 s, 1 to 100 MiB); the body size keeps 1 to 1024 MiB and the page's hint says llama-server refuses a body over 100 MiB.
- **What the bounds allow, plainly.** The gateway's body memory is at most `InFlight` x `BodySize`: 32 x 32 MiB = **1 GiB** by default; at the largest figures **1024 x 1024 MiB = 1 TiB**, which no node here holds: a gateway set near the maxima and then fully loaded is killed by the kernel's out-of-memory killer (and restarted by its unit) long before that. Waiting connections add about 128 KiB each (the head and hyper's buffer): 32 MiB by default, **512 MiB** at a queue of 4096. So the figures are the administrator's responsibility; the page and the docs say what a figure costs (`InFlight` x `BodySize`), and nothing refuses a combination. Two limits beside the gateway's: llama-server refuses a body over 100 MiB itself (its cap, `vendor/cpp-httplib/httplib.h` 142, "What exists" above), so a `BodySize` over 100 only lets the gateway read the body before the backend answers 413 (the page's hint says so, user); and the body must arrive within the fixed 60 s, so 1024 MiB needs about 17 MiB/s from the client. A `QueueWait` of 3600 s gives a client a worst case of 3600 s waiting + 60 s of body + 3600 s to the first byte. 0 is refused for all but the queue length.
- **The write shape**, weighed:

| Option | For | Against |
| --- | --- | --- |
| **A. A new setting `gateway`, value `{bind, port, inFlight, queueLength, queueWait, bodySize}` (recommended)** | One name for one Save; the address code (`judge_listen_choice`, `probe_bind_choice`, `bind_form`) is called, not copied; `gateway.listen` keeps its meaning for the callers that write an address alone | One more name in the closed list |
| B. `gateway.listen` widened to carry the figures | No new name | A setting named "listen" that writes queue figures; its literal form (`ip:port`, the way back to one `Listen` line) cannot carry them, so the name would have two shapes with different reach |
| C. Four plus one settings written in turn by the page | No new write | Not atomic, up to five restarts: what the user ruled out |

- **The value**: JSON, as BL2's `{bind, port}` rides the same verb. Every field optional: **absent keeps the file's line**, `null` **removes it** (the default then applies; for the address, `null` on both removes `Bind` and `Port` and the default 127.0.0.1:23600 applies), a value sets it. `bind` and `port` come **together or not at all** (the address is judged as one choice, as BL2 does). At least one field. Another member, a non-object, a figure that is not a whole non-negative integer, one of `bind`/`port` alone, or no field is `gateway-setting-invalid`, nothing written. The page sends what the user changed; `pai` the flags given.
- **The write**: `SetNodeSetting("gateway", value, expected)` and its `As` form, `configure` (a member of `pai`), one call under the `writing` lock, one action record (never the value). In order, nothing written before the last step:
  1. no `gateway.ini` is `gateway-not-installed` (no file created; on Windows, until GW8, always that);
  2. the value's shape;
  3. the address, when present and not the file's own choice: `judge_listen_choice` (grammar, port, the clash with the web UI and the instances), its refusals as today, named `bind` or `port` by their key;
  4. the four figures present, in the table's order, each against its bounds (its own key, its value the argument);
  5. `expected` against the **section revision**, an opaque SHA-256 over the section's seven key lines as they are (`Bind`, `Port`, `Listen`, `InFlight`, `QueueLength`, `QueueWait`, `BodySize`; BL2's `listen_revision` widened): another is `Changed`;
  6. the address probe (`probe_bind_choice`), only when the address changes;
  7. the edited text written whole (`bind_form` for the address, removing a legacy `Listen` as BL2 does, the `node_settings` text edits for the figures, every other byte kept, `rekey::write_whole`), so the keys land together or not at all;
  8. one try-restart of an active gateway (an inactive one stays stopped and runs the new settings at its next start).
  The first refusal is the answer, address before figures: the error shape (`Refusal`, the bff's 422 `{key, args, field}`) holds one, and the page checks the figures' bounds before it sends, so two refusals at once come only from a client that skips that check; a list would need a new error shape, which can wait. A value equal to the file's lines writes nothing and restarts nothing.
- **Today's `gateway.listen` writers**, folded so there is one write path:
  - **The manager**: `gateway.listen`'s `{bind, port}` form becomes a call of the `gateway` write with those two fields (its `expected` accepted as today's listen revision or the section revision, so a caller of today's shape is not refused); its **literal form stays** as it is, the only way back to a single `Listen` line (BL2), now also keeping the four figures' lines (it removes `Bind` and `Port` only, as today).
  - **`pai`**: `pai node set gateway [--bind <choice>] [--port <n>] [--in-flight <n>|default] [--queue-length <n>|default] [--queue-wait <s>|default] [--body-size <MiB>|default]`, at least one flag, `--bind` and `--port` together; flags left out are left out of the value, so the file's lines stay; `default` sends `null`; it sends the `gateway` row's revision. `pai node set gateway-listen --bind --port` stays as the address-only spelling and sends the same `gateway` write; `pai node set gateway-listen <literal>` stays the literal form. Both print that an active gateway was restarted, and NK3's keyless warning when the address they leave is on the network.
  - **The bff**: `PUT /api/settings/gateway` is the route the page uses (below); `PUT /api/settings/gateway.listen` stays (it reaches the same write) for any caller of today's shape, and the web UI stops using it at GQ5.
  - **The conversion at the manager's start** (BL2: an earlier `Listen` into `Bind`/`Port`) is untouched: it writes the file at start under the same lock, before any save, and leaves the figures' lines alone. It changes the section revision, so a page read before the manager's restart gets 409, as it does today for the address.
- **How the gateway learns them: from its own file, at its start**, and a save **restarts a running gateway at once** (user). The gateway already reads `gateway.ini` at its start (`serve_set`); it builds `Limits` from it, `Limits::DESIGN` supplying the defaults. Alternatives weighed:

| Option | For | Against |
| --- | --- | --- |
| **A. `gateway.ini`, read at start; the save try-restarts an active gateway (chosen)** | The path `gateway.listen` already takes, end to end; the limits are a property of the gateway process, and a gateway on a balancer machine with no manager (step 14) still has its file; no resizing of live semaphores | A save cuts the requests in progress after the 5 s grace |
| B. A field of `GatewayConfig`'s `options`, applied live within 5 s | No restart for the figures | The semaphores resized live (tokio's `forget_permits` only takes free permits, so a shrink needs a debt), the connection cap too; an address change restarts anyway; two sources for one gateway's figures under step 14 |
| C. The file, read again on `SIGHUP` (`ExecReload=`) | No cut for the figures | B's live resizing again, plus a signal path the gateway has not got |

- **The file's keys to the gateway**: `gateway_cfg::parse` reads the four keys with the bounds above (the same per-key functions the manager judges with); a value outside them stops the service with the `config` line naming the key (the rule for every key of the file). **Skew**: an older gateway refuses a key it does not know, so a file saved by a newer manager stops an older gateway at its restart. Both binaries are the framework's, built and deployed together (`-core` and `-gateway` at one version); accepted, and named in the docs.
- **The read**: `NodeSettings` keeps the `gateway.listen` row as it is (the address: `bind`, `port`, `legacy`, `urls`, `effective`, `reason`, its listen `revision`) and gains one row, **`gateway`**: per figure the file's line (`value`, absent when the line is) and the figure in use (`effective`, the default when there is no line), a `reason` (the first line the bounds refuse, keyed as its field), and the **section `revision`** the page's one Save sends. Only while the gateway is installed, as `gateway.listen`; otherwise empty. `node_settings_json` writes it as `{"inFlight": {value, effective}, "queueLength": {...}, "queueWait": {...}, "bodySize": {...}, revision, reason}`; `NODE_SETTING_NAMES` grows from four to five. Not duplicating the address in the new row keeps one reading of it.
- **PROTOCOL**: an additive reply row and a new name for an existing verb; it stays 11 while 11 is in no release (NK's rule, "No key, no header"); if a release ships 11 before GQ2b, raise it then.
- **The bff**: `GET /api/settings` relays the row; `PUT /api/settings/gateway` takes `{"value": {<fields>}, "expected": "<section revision>"}` and answers 204; refusals are 422 with `field` naming the JSON field (`bind`, `port`, `inFlight`, `queueLength`, `queueWait`, `bodySize`; `KEY_IS_FIELD`, the address keys as on the instance route), `gateway-setting-invalid` 422 with no field, 409 `node-setting-changed`, `gateway-not-installed` as today; `Setting::from_name` gains the name.
- **The web place** (for the designer's brief, not wording): **Settings > Gateway**, its read-only Address row becoming the editable address (the shared bind control of brief 66a, moved from Settings > Network with its rules, the legacy Notice included), then four boxes (cap, queue length, wait, body size), **one Save for the page's settings**; the Switch and the keys card keep their own actions. Each box: its number field with its unit (requests, requests, seconds, MiB), its default and bounds in its hint, checked before the Save; the body size's hint says llama-server refuses a body over 100 MiB (user). The Save sends only what changed with the `gateway` row's revision; a refusal shows under the field its `field` names, nothing saved; a 409 is the page's Changed line. While the gateway is running, the Save says before the click that it restarts the gateway and cuts the requests in progress; NK4's network warning follows the address as it does now. The queue length at 0 says that requests over the cap are refused at once. The section may show the cost of the cap and body figures together (`InFlight` x `BodySize` of memory at most; the designer decides whether and how). **Settings > Network** loses its gateway section and keeps the Web UI and the instances' ports. Hidden with the rest of the gateway's sections while the gateway is not installed (brief 62).

**Trust boundaries.** Unchanged: the queue sits behind the key check, so while the node has keys only a key holder can occupy it; keyless on the network, anyone who reaches the port can hold `InFlight + QueueLength + 32` connections instead of 256 (the "No key, no header" warning covers that exposure; the figures are the administrator's). Writing the figures is `configure`, a member of `pai`, through the manager alone; the gateway reads them and writes nothing. The largest figures allow 1 TiB of bodies (1024 x 1024 MiB) and about 512 MiB of waiting heads, far past any node's memory: that is the user's choice (2026-12-11), and the page shows the cost; file descriptors stay under `LimitNOFILE=8192`. Fails closed: a value out of bounds in the file stops the gateway with its line rather than running with a figure nobody chose.

**Slices (each test first; GQ1a first so the queue is useful before the settings exist).**
- **GQ1a, the queue** (pai-gateway). `Limits` gains `queue_length: 256` and `queue_wait: 30 s` in `DESIGN`; `connections` derived as above where `serve_set` builds `Limits`. No sleeps: a test waits on a condition with a bound (the gated upstream's hits, a `Gateway::queued()` count for tests or a test seam of the same kind, the answer itself), and a short injected `queue_wait` is waited for by the 429 arriving, under a bound. The two GW4 tests that expect an immediate 429 at `in_flight = 1` set `queue_length = 0`. Done when: with one place, a second request waits and is answered 200 when the first ends, its line with `queued_ms`; with one place and a queue of 1, a third is 429 `too_many_requests`, `Retry-After: 1`, at once and never reaches the upstream; a waiter whose wait ends is 429 `queue_timeout`, `Retry-After: 1`, outcome `wait-timeout`, never relayed; two waiters reach the upstream in the order they queued; a waiter whose client closes never reaches the upstream and the waiter behind it is relayed; `queue_length = 0` is today's 429; an oversized body that waited is 413 only after it gets its place; a wait longer than an injected `first_byte` followed by a prompt upstream answer is 200, not 504; `GET /v1/models` answers while every place and the queue are full; `Limits::DESIGN.connections` is 320.
- **GQ2a, the file and the unit** (pai-core `gateway_cfg`, pai-gateway `serve_set`, xtask). Done when: the four keys parse with their bounds, each bound and the value past it pinned (0 and 1025 for the cap, -1 and 4097 for the queue, 0 and 3601 for the wait, 0 and 1025 for the body), the refusal naming the key; a file without them gives the defaults; the gateway's `Limits` follow the file (an `InFlight` of 1 with a `QueueLength` of 0 gives the immediate 429; a `BodySize` of 1 gives 413 to a body over 1 MiB, `body_bytes` being `BodySize` x 1 MiB); the derived connections follow `InFlight` and `QueueLength`; the unit carries `LimitNOFILE=8192`, pinned in xtask.
- **GQ2b, the manager** (pai-core `node_settings`, `client.rs`; pai-manager). Done when: `SetNodeSetting("gateway")` with an address and two figures writes `Bind`, `Port` and both lines in one write, keeping the other lines and every other byte, and try-restarts an active gateway exactly once (an inactive one not; a value equal to the file restarts nothing); an absent field keeps its line, `null` removes it; a refused address with valid figures writes nothing and answers the address's key, a valid address with a figure out of bounds writes nothing and answers that figure's key, with two figures out the first in the table's order; each bound and the value past it refused per figure; `bind` without `port`, an unknown member, a malformed value and an empty object are `gateway-setting-invalid`; a stale section revision is `Changed`, and a change to any of the seven lines makes the old revision stale; the probe runs only when the address changes; no `gateway.ini` is `gateway-not-installed`; `gateway.listen`'s `{bind, port}` form writes through the same path and keeps the figures' lines, its literal form removes `Bind` and `Port` and keeps them too; `NodeSettings` answers the `gateway` row (each figure's value and effective figure, the section revision, a reason for a refused line; empty while not installed) beside the unchanged `gateway.listen` row; both transports and the `As` form carry it; one action record per call, without the value.
- **GQ3, the bff** (pai-bff). Done when: `GET /api/settings` carries the `gateway` row; `PUT /api/settings/gateway` answers 204, 422 with `field` for each figure's key and for the address keys (`bind`, `port`), 422 without for a malformed value, 409 for a stale revision, 401 with no session, 403 ending the session as the other settings; `PUT /api/settings/gateway.listen` answers as before.
- **GQ4, `pai`** (pai-cli, pai-app). Done when: `node set gateway` with one flag sends a value with that one field and the row's revision, several flags one value, `--bind` without `--port` and no flag are usage errors, `default` sends `null`; `node set gateway-listen --bind --port` sends the same `gateway` write with the two fields; the literal `gateway-listen` form is unchanged; a refusal prints its `cli.toml` text; the restart line prints only when the gateway was active, NK3's warning when the address left is on the network; `node show` prints the four figures.
- **GQ5, the web move** (fe, after the designer's brief). Done when: Settings > Gateway shows the address control and the four boxes as briefed, its one Save sends only what changed with the revision and lands a refusal under its field with nothing saved, the body size's hint names llama-server's 100 MiB; Settings > Network has no gateway section and its Web UI and instances' ports save as before; with the UX check.
- **GQ6, docs** (docs agent): `crates/README.md` "The gateway" Limits and config lines, `pai node set gateway`, `crates/bff/README.md` and `fe/briefs/api-contract.md` for the row and the route, the AGENTS.md lines naming Settings > Network's gateway save or a gateway limit, the skew note and the memory cost above.

**Decided by the coordinator (2026-12-11, open to the user):** today's `gateway.listen` write paths stay, as thin forms of the `gateway` write (existing callers keep working; the literal form stays the way back to a single `Listen` line); the page shows the memory cost (in flight x body size) beside the boxes, worded by the designer.

Waiting until asked: a queue per model or per key, a priority between chat and embeddings, live changes without a restart (option B), a `Retry-After` computed from the queue.

### The request log

One JSON line per request when it ends, the refused ones included, written by a guard's `Drop`:
`{"event":"request","client","forwarded_by","user_agent","key","route","model","backend","retried","queued_ms","waited_ms","activated","status","stream","outcome","ms","first_byte_ms","prompt_tokens","completion_tokens"}`;
`key` the id, `queued_ms` the time waiting for a place (GQ1, present only when the request waited), `waited_ms` the time in the switch queue, `activated` the instance that was started while it waited, `outcome` `done`, `refused`, `wait-timeout` (the switch's wait, or GQ1's wait for a place), `client-closed` (499 when no status was sent), `upstream-error` or `shutdown`, unknown fields absent.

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
it has no type for a counter. Written by hand (a few tens of lines), no client library. Built from the relay's own copy of the answers: no scrape of the instances, whose `--metrics` is off by default.

**Where and who.** On the gateway's own listener, with an API key as every route (`Authorization: Bearer`, which Prometheus sends). Every key may read it: the labels are the model names that `GET /v1/models` lists and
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
| `waiting` | gauge | `model` |
| `switches_total` (as the gateway saw them) | counter | `backend`, `outcome` |
| `switch_seconds` (first `closed` or `starting` seen to ready), `queue_wait_seconds` | histograms | `backend` |
| `backend_up` | gauge | `backend` |
| `failovers_total` | counter | `model` |
| `affinity_total` | counter | `result` (`hit`, `new`, `moved`) |
| `config_age_seconds`, `build_info` | gauges | none, `version` |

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
- In memory, zero at each start (a counter reset is what `rate()` expects). Keeping history is the collector's, or 13d's later, which can read the same registry.
- **Adding one** is one row in one table in `gateway/metrics.rs` (name, type, help, labels), the rendering read from it; names are stable, a changed meaning takes a new name. The help texts are the collector's, literal in the code as the units' descriptions are (read by programs).
- Fed where the log line is written (the same guard), so a request is in both or in neither.

### Trust boundaries

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Client to gateway | The API key, plain HTTP; nobody while the node has no key ("No key, no header") | On the wire: read prompts and keys. With a key: use every model, evict idle ones by autoload, make the manager switch between marked instances, hold 32 places | 401 |
| Gateway to a backend | The address the source gave | A lying server sees prompts, never a key; on another node's wire, prompts in clear until step 14 decides | 502 |
| Gateway to the manager | Its OS account (`is_gateway`) | A compromised gateway: read hashes, addresses, prompts in flight; ask for marked instances, decided by the manager; no administrator right, no other call | `NotAuthorized`; no first answer: 503 |
| Gateway to the director (step 14) | mTLS, the gateway's own certificate | The same; the director can send clients' prompts anywhere, as it governs the nodes | handshake refused |
| Administrator to keys | The session or polkit / the pipe token, group `pai` | Create keys, recorded with their name | refused, recorded |
| Client to an instance's own port | **Nobody** (the user's decision) | Everything: the gateway is a gate only for instances on `127.0.0.1`, or behind a firewall for other nodes | no |

### Slices (each test first)

Every one is doable before the director.

- **GW1, pai-core, pure.** `api_keys.rs`, and `gateway_cfg.rs` reduced to the bootstrap. Done when: a drawn key verifies, one digit changed does not, a broken or repeated section is an error, no `Debug`
  prints a secret, a bad `Listen` or `Source` is refused.
- **GW2a, the key record and its three verbs** with their `As` (in progress). Done when: a non-member is refused; the file is 0600 and holds no key, nor do the logs.
- **GW2b, `GatewayConfig`, `is_gateway`, both transports**, the protocol 5 that GW2b1 raised (no release has it, so not raised again), the address check on `gateway.ini`. The rows carry every instance with `state`, `group` (null) and `startable` (false) from the start, so GW6 adds no
  field. Done when: refused to root, the bff and a `pai` member alike; a stopped instance is a row with its names; two instances of one profile answer one token; a record that does not parse answers its rows with no keys, an unreadable one (a folder in its place) is an error; a missing render is a row with no models and an unresolvable host no row, the others answered; an answer past the bound keeps every key; no `gateway.ini` leaves 23600 free, a present one with no `Listen` does not; an address on the gateway's port is refused.
- **GW2c, `pai key`.** Done when: the key is printed once by `create` and never by `list`.
- **GW3, the binary, `GET /v1/models`, the log line.** The pull, the last good answer, keys, probes. Done when, with stub source and backends: no answer yet is 503; the source gone changes nothing; a deleted key is 401 at the next pull; a bad answer keeps the
  last; a model the backend does not list is absent, as is a stopped instance's, which is never probed; down after two probes and back; no path in the answer.
- **GW4, the relay, least in flight, failover, packaging (Linux). The first usable slice: one node, several instances.** Done when: **one address and one key answer a chat from the LLM instance and
  embeddings from the embedding instance, on their two ports**; the body arrives identical (a schema with unsorted keys), only the listed headers; chunks arrive
  before the stub ends; the client's drop closes the stub's socket within 1 s before headers and mid-stream; two concurrent requests take two backends of one token; a refused connect and a 503 go to the second once, a 500
  and a cut stream do not; 404, 413, 429, 502, 503, 508; tokens from `usage` and `timings`; no prompt in any line; the 5 s stop; the unit disabled, the package requiring nothing. On this node: one real client
  against `embedding` (the user's go-ahead), and a check that the probes do not fill the instance's journal.
- **GW4m, metrics** (after GW4; the switch and affinity rows come with GW7 and GW5). Done when: 401 without a key; the text parses by a reader in the test, every histogram ending in `+Inf` equal to its count; after two stub answers the token and second
  counters are the sums of their `timings`, cached apart from processed; an answer with `usage` alone moves the untimed pair and no seconds; a cancelled stream counts once and adds no token; 100 unknown model names add no series; no key id or address in the text.
- **GW5, conversation affinity.** Done when: growing turns stay on one backend while another is idle, another first message goes to the other, a down one moves and sticks, the table is bounded.
- **GW6a, the two keys** and their verbs, `pai instance group` and `gateway-start`, the boot rule, `startable` and `group` in the rows. Done when: a non-member is refused; an unmarked stopped instance is not startable; a second boot member is refused.
- **GW6b, the `Switcher`**, pure over a clock, the service seam and a `/slots` seam: a table test per state and exit above. Done when: an unmarked or ungrouped instance is never started or stopped; stay, drain limit, its 60 s and the cooling hold; the oldest want by the manager's clock wins; a lying `in_flight` of 0 with a busy slot
  does not stop; a silent session ends a drain; a failed start brings the others back once; a person's stop wins; the target's start is asked only after the others are inactive.
- **GW6c, `EngineSync` on both transports**, the thread, the action record. Done when: refused to anyone but the gateway; a write during a switch is not blocked; an oversized or malformed report is refused and changes nothing.
- **GW7a, the gateway obeys**: the sync loop, holding, `closed`, the verdicts, the caps. Done when, with a stub manager: ten waiters make one want; no request reaches a closed backend and its epoch is reported only then; a `refused` is 503 with `Retry-After`; a client that leaves ends its want; the manager gone reopens after 15 s; the embedding answers throughout.
- **GW7b, the stream's keep-alive** and the log fields. Then the real run on this node: `llm` and a second LLM in one group, the user's go-ahead.
- **GW8, Windows**: service, file log, MSI, the pipe's SDDL for its SID. Type-checked, then CI.
- **GW9, options and tags**: trusted proxies in the manager's record; `tag:<tag>` and `tags` in the list, `model` replaced in its span.
- **GW10, the web UI**: keys, groups, the start mark, the gateway's state (designer's brief first).
- With step 14: `Source = director`, the certificate, the disk cache, `<name>@<node>`.

Documentation and the drawn views follow GW4. Waiting until asked: a metrics-only key, foreign servers and their keys and TLS, TLS for clients, expiry, per-key models, quotas, weights, per-backend concurrency, macOS.

**What GW1's tests kept and changed** (closed, bf02f17b). `api_keys.rs`, `api_keys_tests.rs` (32 tests) and `lib.rs`'s two modules stay, every test as written; the comment saying the gateway's machine keeps the
record says the manager does. `gateway_cfg.rs` keeps `parse`, `DEFAULT_LISTEN` and `ConfigError`; `Config` becomes `{listen, source}`, `Source` an enum with `Manager` alone; `Backend` and `local_instances` go. Of its 15 tests the 5 on
`Listen` stay; the 3 on `LocalInstances` and the 7 on `[Backend]` go. Added: `Source` absent and `manager` read the same; `director` is refused, naming the key; another word and a blank are refused; a `[Backend x]` section is refused, not ignored, and so is an unknown key of `[Gateway]` (a
leftover must not look applied).

**Decisions.** None open. The user (2026-12-03): only instances marked `GatewayStart`, off until set; 300 s and 120 s fixed; the manager decides. The step 14 lines are proposals for that step.

## Default TCP ports (`PLAN.md` step 10 item 13e, user 2026-12-03): designed 2026-12-03, not built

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

- **`[Node] EnginePorts = 23620-23699`** in `manager.ini`, by hand, as `ModelsDir`: two decimal ports joined by `-`, spaces around them allowed, 1024 <= first <= last <= 65535 (an instance has no capability for less). No key or no file: 23620-23699. Parsed in `node_config`, read at each create, so no restart.
- **A value that does not parse, or a `manager.ini` that cannot be read, refuses the proposal** (`engine-ports-invalid`, the value; `Io`), and only that: nothing else reads the key, an explicit port still works, and a fallback would open a port the administrator did not choose.
- **The proposal** (`proposed_port`, `CreateInstance` with no port): the range's lowest port that no instance of the record holds (as today) and no component's file holds (`bff_cfg::listen`, `gateway_cfg::listen`; the director's and the node channel's join with step 14). Range full: `no-free-port`, its two values kept, its text
  naming the range and the key. `FIRST_PROPOSED_PORT`, `LAST_PROPOSED_PORT` and `with_port_search` go. Nothing is probed on the machine: a stopped program's port cannot be seen, and a busy one is the launch's own error, as today.
- **An explicit port** outside the range is allowed (`PORT`'s rule, 1 to 65535). **A component's port is refused whatever the address** (`AddressInUse` naming the service) on an explicit create and on `SetInstanceAddress`: by address alone, 192.168.1.5:23601 beside a bff on 127.0.0.1:23601 passes today and breaks when the bff moves
  to `0.0.0.0`. A server file's save keeps the address rule, and an instance already there is not judged until its address is set again.

### Engine's own default, the shipped instance, macOS

`server_cfg::DEFAULT_PORT` stays **9931**: it is llama-server's own, what a launch with no `--port` binds, and it must track the engine. It still applies to an instance whose record and profile name no port (a migrated one), and to macOS, where `pai` runs llama-server with the user's `server.ini` and there is no manager: unchanged.
The shipped `instances.ini` (both OSes' defaults) gets `Port = 23620`; it is copied only when missing, and the re-key keeps `Port`, so only a new engine install takes it.

### The web UI's default, and the upgrade

No package ships `bff.ini`, so changing `DEFAULT_LISTEN` would move every install with no `Listen`.

| Option | Cost |
|---|---|
| A. Change the code default, say so in the notes | Breaks bookmarks, proxies and firewalls: against the user's word |
| B. Change the code default, and on upgrade write `Listen = 127.0.0.1:8590` where it is missing | Scripts that judge an INI and the old version, three times (deb, rpm, MSI custom action); one that fails moves the service |
| **C. Keep the code default 8590 for a file with no `Listen`; a first install writes `bff.ini` (recommended)** | The default lives in what is installed; a file deleted by hand is 8590 again (on Windows, until a repair restores it with 23601). One that fails keeps the old port |

C. `DEFAULT_LISTEN` keeps 8590, its comment saying why; a second constant, `INSTALL_LISTEN` 127.0.0.1:23601, is what the packages write, `[Bff]` and `Listen` alone, only when there is no `bff.ini`:
- **deb**: postinst, `configure` with an empty `$2`, before the start. **rpm**: `%post` with `$1 -eq 1`. A `bff.ini` already there (a removal keeps it) is not touched. The deb purge removes it (a config file its script made); rpm has no purge and keeps it.
- **MSI**: a file component, `NeverOverwrite`, `Permanent`, `Condition="NOT Installed AND NOT WIX_UPGRADE_DETECTED"` (an upgrade writes nothing; the component is not Transitive, so once installed a repair restores a deleted file with 23601, and `NeverOverwrite` alone protects an existing one), with a DACL of its own: SYSTEM and Administrators full, `ALL SERVICES` **and Users read**. Users have no ACE on `config\`, so without it the file's mere existence breaks `pai web` and the
  Start Menu for everyone (`web-unreadable-bff`); the file holds an address and a public client id, no secret. A path known is opened without list rights (bypass traverse). To be confirmed in CI, as a user.
- **The gateway** was never released: `gateway_cfg::DEFAULT_LISTEN` and the shipped `gateway.ini` become 23600 together. An unedited conffile is replaced by dpkg's and rpm's own rule: the one thing that moves, on a machine that installed an unreleased build.

Nothing else learns a port: the shortcuts and the desktop file run `pai web`, which reads `bff.ini`; `opencode.json` is built from the instance's address; no package opens a firewall.

### Slices (test first)

1. **P1, `node_config::engine_ports`** (pai-core). Done when: no key, the default; `23620-23699` with and without spaces; `0-5`, `1023-2000`, `9-8`, `a-b`, `23620`, blank, `70000` refused with the value; a key in another section ignored.
2. **P2, the manager's proposal and refusals.** Done when: the first instance gets 23620 and the second 23621; a `gateway.ini` or `bff.ini` inside the range is skipped; a one-port range full is `no-free-port` with both ends; a bad key refuses a create with no port and not one with a port; 9000 explicit is created; a component's port on another address is
   `AddressInUse`, on create and on `SetInstanceAddress`; an instance already there is left. Texts in `cli.toml`.
3. **P3, the shipped defaults.** Done when: `instances.ini` of both OSes says 23620 and the re-key keeps it; `gateway_cfg` and `gateway.ini` say 23600; `DEFAULT_LISTEN` still says 8590 and `DEFAULT_PORT` 9931 (a test each, they are promises).
4. **P4, first install writes `bff.ini`** (xtask, the wxs). Done when: the deb script run on an empty root writes it, with `$2` set does not, with a file there does not; the rpm's `$1` likewise; the MSI text has the conditions and the DACL. CI's Windows run asks 23601 on a fresh install, as a plain user for `pai web`'s read, and after a repair.
5. **P5, the web UI's text** `instance-new-note` (designer): no number ("the node's engine range").
6. **P6, docs**: README, `crates/README.md`, `crates/bff/README.md`, `docs/build-packaging.md`, `installer/`, `AGENTS.md`, the generated `docs/architecture` pages, the playbook's :8590 checks; one page with the table above. Tests that use 8581 or 8590 only as a number stay.

## Settings for PAI's own components (`PLAN.md` step 13f, user 2026-12-04): designed 2026-12-04, NS1 to NS5d and NS7 built (by 2026-12-10), NS6 amended 2026-12-10

The web UI gets a Settings menu where an administrator sets the framework's own files, not the engines': Network (the web UI's
address `bff.ini` `[Bff] Listen`, the gateway's `gateway.ini` `[Gateway] Listen`, the engines' range `manager.ini` `[Node] EnginePorts`),
System (`manager.ini` `[Node] ModelsDir`) and Gateway (on or off). A move of the web UI asks for confirmation, restarts the web service
and shows a link to the new address (user, 2026-12-04).

**Scope: this machine only** (user, 2026-12-04). Settings > Gateway and the node settings act on the components of the machine whose
manager answers: its own `bff.ini`, `gateway.ini`, `manager.ini` and units. The manager manages only its local gateway; a gateway or web UI
on another host is managed by that host's own manager, and across hosts by the director (step 14, Part 2 "Scope: PAI's components on
every enrolled host").

### What exists (read 2026-12-04, at 0c8fd879)

- **The three files are root's, and no client writes them.** `bff.ini` is written once by a first install (deb postinst, rpm `%post`,
  MSI `BffConfigFile` with its own DACL: SYSTEM and Administrators full, Users and `ALL SERVICES` read) and holds `[Bff] Listen`, `[Bff] Hosts`
  and `[Hf] ClientId`; the bff reads it at its start only (`crates/bff/src/listen.rs`, `serve.rs`). `gateway.ini` is the `-gateway`
  package's conffile (`xtask/src/linux/system_files.rs` `GATEWAY_CONFIG`), `[Gateway]` `Listen` and `Source`, nothing else
  (`gateway_cfg::parse` refuses any other key, and `Source` takes `manager` alone until step 14). `manager.ini` is shipped by nobody; the
  manager writes only the `[Node] ModelsDir` fill of the migration (`rekey.rs`), and `[Node]` has no key but `ModelsDir` and `EnginePorts`
  (`node_config::node_key`'s two callers). So "the other node keys the manager reads" are none today: System is `ModelsDir` alone.
- **The manager serves only the engine's folder.** `ReadFile`/`WriteFile` resolve a name in `paths::engine_config_dir()` and nothing
  else (`service.rs` `file_path`); the framework's folder is `paths::system_config_dir()`. Its writes are temp plus `rename` under the
  `writing` mutex (`write_served_file`), which on Windows gives the new file the folder's inherited DACL: for `bff.ini` that would drop the
  Users read the MSI put on it, and break `pai web` and the Start Menu for every user (`web-unreadable-bff`).
- **Readers.** `EnginePorts` is read at each create (`proposed_port`); `ModelsDir` at each models listing and at each instance launch
  (`launch.rs` 316, as `LLAMA_CACHE`), so running instances keep the old folder until restarted; the bff reads `Listen` at its start; the
  gateway reads `gateway.ini` at its start. The address checks already judge both services' files (`check_binding`, `proposed_port`,
  `AddressInUse` naming `private-ai-bff` or `private-ai-gateway`).
- **Service control is instance-shaped.** `ServiceControl` formats `llama.cpp@<id>.service` (`dbus.rs` `SystemdService`) and
  `llama.cpp_<id>` (`scm.rs`); nothing in the manager names the bff's or the gateway's unit. The gateway has no Windows service (GW8).
- **Stops.** The bff serves under `with_graceful_shutdown` on SIGTERM (`serve.rs`): systemd's stop lets an answer in flight finish.

### Who writes the files and how a client asks

| Option | For | Against |
| --- | --- | --- |
| A. Serve the three files through `ReadFile`/`WriteFileIf` (whole text) | No new verb; compare-and-swap exists | Each client builds INI text; every rule of each file's grammar must be judged on a whole-file write (`[Hf] ClientId`, `Hosts`, `Source`); a restart is a side effect a file write cannot express; the name space of `file_path` grows into a second folder |
| **B. Typed verbs over a closed list of settings (recommended)** | The manager edits one key line (`ini::text::set_key`, comments kept), knows what each change needs (a probe, a restart), and logs the setting by name | A new verb pair and a protocol step |
| C. The bff gets write rights on `bff.ini` | No manager change | The bff, the one service facing the network, writes a root file and can no longer be the account that "writes no file"; Windows ACL change; nothing for `gateway.ini` or `manager.ini` |

**B.** The bff stays without rights; the manager stays the one writer, as for every other file.

- **`NodeSettings() -> json`**, no `As` form, no right asked: addresses, ports and a path are not secrets, and the route is behind a
  session anyway (`/api/version`'s precedent). Answer, per setting, the value as the file writes it (or `null`), the effective value and the
  keyed reason when the file's value is refused (`node-models-dir-refused`, `engine-ports-invalid`, an unreadable or unparsable file); plus
  `gateway: {installed, enabled, state}` (state as `InstanceState`'s words; Windows `installed: false` until GW8) and `gatewaySource`
  (read only: `manager`).
- **`SetNodeSetting(s key, s value, s expected) -> json`** and **`SetNodeSettingAs(s principal, ...)`**. `key` is one of a closed list,
  each bound to one file, section and key in the manager, never taken from the caller:

  | Setting | File, key | Applied by | Check (keys in `checks.rs`, texts in `cli.toml` and `en_US.json`) |
  | --- | --- | --- | --- |
  | `web.listen` | `bff.ini` `[Bff] Bind` and `Port` (or the literal `Listen`, BL2) | the manager restarts `private-ai-bff` after a grace (below) | the address rule, the port rule, the probe |
  | `gateway.listen` | `gateway.ini` `[Gateway] Bind` and `Port` (or the literal `Listen`, BL2) | `try-restart` of `private-ai-gateway` (a stopped one stays stopped) | the same; refused `gateway-not-installed` when there is no `gateway.ini` (no file is written for an absent package) |
  | `node.engine-ports` | `manager.ini` `[Node] EnginePorts` | nothing: read at the next create | `node_config::engine_ports`; the range may not hold the bff's or the gateway's port (`engine-ports-hold-component`, range, service, port); instances outside the new range stay where they are |
  | `node.models-dir` | `manager.ini` `[Node] ModelsDir` | nothing restarts: the manager's next listing, download, adoption and file delete read it; no running instance uses it (amended 2026-12-10, "NS6 as designed on what NS4, NS5 and CM built" below) | `checks::node_models_dir` (absolute, no `;` or `#`, an existing folder), the instance account's access probe, no download running; nothing is created, moved or chowned |

  `expected` is the value the page read (the file's value, empty for none): another value now is `Changed`, nothing written, so two
  administrators do not overwrite each other blind. An empty `value` removes the line (`ini::text::remove_key`), the default then applying;
  for `web.listen` the empty value is the exception (amended 2026-12-10, "NS5 as designed on what NS4 built" below): it writes the
  install's address 127.0.0.1:23601, never removes the line. A missing section is appended; `set_key` already collapses a key
  repeated in the section onto its first line, so the manager's readers (first line) and the bff's (`parse_sections`, last line) agree
  after any save.
- **`SetGatewayEnabled(b on)`** and **`SetGatewayEnabledAs(s principal, b on)`**: on is `ResetFailedUnit`, `EnableUnitFiles`, `Reload`,
  `StartUnit` (a unit `failed` by the start limit after a bad file starts again); off is `StopUnit`, `DisableUnitFiles`, `Reload`
  (systemd's D-Bus API, as `SystemdService::set_boot_enabled` and `remove` use it today). Not installed (`LoadState` `not-found`):
  `gateway-not-installed`. The answer is the new state; a start that fails is the unit's `failed`, which the page shows with the journal's
  name.
- **Gate**: `configure`, as every write: polkit `org.privateai.manager.configure` for a desktop caller (`pai` members, `auth_self_keep`),
  the `pai` token on Windows, and for `As` the bff's account vouching for a current `pai` member ("Acting for a signed-in user"). Every
  call, done or refused, is an action record (`set_node_setting`, the setting's name as target; `set_gateway_enabled`), never the value of
  a refused address beyond what the key's text shows. `is_gateway` is refused first, as everywhere.
- **Seam**: a new `ComponentControl` trait (`restart`, `try_restart`, `state`, `enabled`, `set_enabled`) over a closed
  `enum Component { Bff, Gateway }` that maps to `private-ai-bff.service` / `private-ai-gateway.service` and to the SCM names
  `private-ai-bff` / `private-ai-gateway`. `ServiceControl` stays instance-only, so no instance verb can be pointed at a framework
  unit, and no unit name ever comes from a caller.
- **Protocol 9** as built (NS4a dc2c1936, NS4b 144a1f00 folding the `As` form into it; this record said 6 when written, the steps
  between took 6 to 8). Additive; an older manager answers `UnknownMethod` / `BadRequest`, a skew only a broken install has. NS5 and
  NS6 add no verb and no protocol step: `web.listen` and `node.models-dir` are keys of the same verb. NS7's `SetGatewayEnabled(As)` is
  PROTOCOL 10 (built 2026-12-10).

### The checks of an address

One function in `pai-core` (`checks::component_listen`), used by the manager, so the CLI and the web are judged alike:

1. `ip:port`, never a host name (`bff_cfg::parse_listen`'s form); else `node-listen-invalid`.
2. Port 1024 to 65535: neither service has a capability (both units: `CapabilityBoundingSet=`); else `node-listen-invalid`.
3. Not inside the engines' range (`node-port-in-engine-range`, port, range): the range is the engines'; a file already holding such a port
   by hand is still read as today (P2 skips it), only a save refuses it.
4. Not the other component's port, not any instance's port in `instances.ini`, whatever the address (13e's rule): `AddressInUse` naming
   the holder (the instance by label or `<engine> :<port>`, or the service).
5. **The probe**, by the manager, before writing: bind a TCP listener on the new address and close it at once. When the new port equals
   the component's current port, bind the new IP with port 0 instead: on Linux a listening `127.0.0.1:23601` makes a bind of
   `0.0.0.0:23601` fail, and the holder is the component itself. A failure is `node-listen-unavailable` (the address): the IP is not this
   machine's, or something else holds the port. It is racy (a program may take the port after it) and says nothing about whether the
   administrator's browser can reach the address; it catches the likely mistakes (a typed IP, a busy port) before the web UI goes away.

Rejected: probing nothing (as instance ports do). An instance that fails to bind shows its failure on the page that started it; the web
UI that fails to bind has no page left to show it on.

### Moving the web UI (`web.listen`)

The order, each step's failure leaving the earlier ones as they were:

1. The fe's confirmation names the new address (designer). The fe warns when its own page's host is not a loopback name and the new
   address is a loopback one: this browser will lose the web UI.
2. The bff calls `SetNodeSettingAs(user, "web.listen", value, expected)`. The manager judges (above), writes `bff.ini` atomically under
   `writing`, records the action, **answers**, and only then starts a thread that waits **2 s** and asks for the bff's restart
   (`RestartUnit` `replace`; on Windows stop, wait for `SERVICE_STOPPED` with a bound, start). A refusal writes nothing and restarts
   nothing.
3. The bff answers the browser 200 `{url}` within that grace. The url is `http://` plus: the new IP literal when the address names one;
   the browser's own `Host` name with the new port when it is the wildcard (the new bff accepts the machine's names and literals there);
   IPv6 in brackets. A name or literal the new bff's `Host` guard accepts in each case (`crates/bff/README.md`: IP literals always,
   machine names and `localhost` by its rules).
4. systemd's SIGTERM reaches the bff after the answer; `with_graceful_shutdown` lets an answer still in flight finish. The new process
   binds the new address. Sessions are in memory, so the administrator signs in again at the link (the cookie is per host, not per port,
   and dead anyway).

| Option for the restart | For | Against |
| --- | --- | --- |
| **A. The manager restarts the bff after a grace (recommended)** | One call; the same on systemd and the SCM; the CLI's `pai node set web-listen` uses it as is | A fixed 2 s wait in production code (not a test); the manager gains the right to restart one more fixed unit, which it already has as root |
| B. The bff exits on its own after the answer drains, the unit restarting it (`RestartForceExitStatus=`, systemd.service(5)) | No timer: the drain decides | On Windows the SCM runs failure actions on a clean stop only with `FailureActionsOnNonCrashFailures`, so it needs a crash or a new MSI flag; the CLI's change would still need a restart from someone |
| C. The fe asks for the restart in a second call | Explicit | The second call can be lost (tab closed): the file says one address and the service listens at another until a reboot |

**What fails.** The new bff cannot bind (the probe passed, then the address went away): the unit restarts it on failure, then stops
(`failed`); the web UI is gone until someone on the machine fixes it: `pai node set web-listen <addr>` (polkit `configure`) or an edit of
`bff.ini` and a restart. That is the price of no automatic rollback: user decision 1 below. A manager that dies between the write and the
restart leaves the new file and the old process: the next restart of the bff (boot, upgrade) applies it; the page told the user to follow
the link, which then does not answer, and `pai node show` tells the two apart (file vs `ss`), accepted as rare.

### NS5 as designed on what NS4 built (amended 2026-12-10, read at 3ab1be11)

This section refines "Moving the web UI" above for the code NS4 left; where the two differ, this one holds. The user's decisions of
2026-12-04 stand: a probe before the write, no automatic rollback, the way back `pai node set web-listen` on the machine, `pai` members.

**What NS4 left that NS5 meets** (read at 3ab1be11):

- `Manager::set_node_setting` (`crates/manager/src/manager/service.rs` ~1907) answers `Io(Unsupported)` for `web.listen`; the bff relays it
  as a manager failure. `set_gateway_listen` is the model: read, judge, compare `expected`, probe, `write_whole`, restart.
- **The production `ComponentControl::restart` and `try_restart` are stubs** on both service managers: `SystemdComponents`
  (`dbus.rs` ~2578) and `ScmComponents` (`windows/scm.rs` ~313) answer `ServiceError("not implemented")`. Only the tests' fake restarts.
  So at 3ab1be11 a `gateway.listen` save on a node whose gateway is `active` wrote the file and then answered 502 `client-service-failed`;
  no node met it then (this node's gateway was installed disabled; it runs since 2026-12-10, after NS5a built both restarts). NS5a
  builds both, since `web.listen` needs `restart`.
- The probe's "same port" rule reads the file's `Listen` line (`current`). A file with no line has the component on its default
  (`gateway_cfg::DEFAULT_LISTEN`, `bff_cfg::DEFAULT_LISTEN`), so a move from that default to the wildcard on the same port is probed on the
  held port and refused `node-listen-unavailable`. NS5a judges the held address with `listen_at` (the effective address), for both.
- `write_whole` is temp plus `fs::rename` (`rekey.rs` ~640). On Linux it keeps the file's mode and owner (`write_tmp`); on Windows it is
  `MoveFileExW`, whose page says nothing on whose DACL survives, and `bff.ini` carries its own (Users read). NS5b adds the `ReplaceFileW` path
  "Files on disk" asks, for `bff.ini` on Windows only.
- The bff's `settings_failure` (`crates/bff/src/node.rs` ~372) maps a gateway holder to 422 `gateway-port-in-use` and the bff to
  `bff-port-in-use`. Both keys have web texts (`en_US.json` `api-gateway-port-in-use`, `api-bff-port-in-use`), but both say "an instance
  may not share it". That is wrong on the Settings page, where the web UI or the gateway is what is moving.
- `bff_cfg::DEFAULT_LISTEN` is 127.0.0.1:8590 **on purpose** ("The web UI's default, and the upgrade", option C: an install from before
  P4 with no `Listen` stays where it is). The install's 23601 is `xtask::common::INSTALL_LISTEN`, which `pai-core` cannot see. So
  `GET /api/settings` gives `web.listen` the default 8590 (`node.rs` `settings_json`), and an empty save would remove the line and move a
  fresh install from 23601 to 8590.

**1. The default: the empty value writes the install's address.**

| Option | For | Against |
| --- | --- | --- |
| A. `DEFAULT_LISTEN` becomes 23601 | One constant | Moves every install that has no `Listen` (installed before P4, then upgraded: P4 writes `bff.ini` only on a first install). That is against the user's "an upgrade moves nothing" (2026-12-03) |
| **B. `DEFAULT_LISTEN` stays 8590 for a file with no line; `INSTALL_LISTEN` moves to `pai-core` (`bff_cfg::INSTALL_LISTEN`, 127.0.0.1:23601, xtask importing it); an empty `web.listen` save writes `Listen = 127.0.0.1:23601`, judged and probed as that value; `GET /api/settings` and `pai node show` give it as the default (recommended)** | Nothing moves on an upgrade. "Default" means what a fresh install listens on. One constant serves the packages, the manager, the bff and `pai` | `web.listen` is the one setting whose empty value writes a line. A file with no line shows effective 8590 beside the default 23601, which is true: Default would move it |
| C. Keep both as they are | No change | Default moves a fresh install to 8590, a port nothing else names any more |

B. Its tests pin both promises: `DEFAULT_LISTEN` is still 8590 (P3's test stays), and an empty save writes 23601.

**2. The manager's write and the restart (option A of the restart table, made concrete).**

`set_node_setting` gets the `WebListen` arm, `set_web_listen(value, expected)`. Under `writing`, in this order:

1. Read `bff.ini`. A missing file is text `""` (the bff then listens on `DEFAULT_LISTEN`, and the write creates the file). An unreadable
   file is `Io`.
2. `value` empty becomes `INSTALL_LISTEN`. Then judge it with `component_listen` (`judge_component_listen(Component::Bff, value)`, the
   generalised `judge_gateway_listen`): the address rule, ports 1024 to 65535, outside `[Node] EnginePorts` (`node-port-in-engine-range`),
   not the gateway's port (`gateway_cfg::listen_at`; with no `gateway.ini` that is `gateway_cfg::DEFAULT_LISTEN`, the reserved 23600, as
   P2 reads it), and not any instance's port in `instances.ini` (`AddressInUse` naming the instance by its display name).
3. The file's line differs from `expected`: `Changed`, nothing written.
4. The new value equals the file's line: done, nothing written, nothing restarted (`Ok`).
5. The probe: bind the new address and close it at once. When the new port is the port the bff holds (`bff_cfg::listen_at`, the effective
   address, not the line), bind the new IP on port 0 instead. A failure is `node-listen-unavailable`.
6. Write the one line with `node_settings::apply` over `write_whole` (Linux; mode and owner kept, 0644 root for a new file). On Windows
   use `ReplaceFileW`, or for a missing file a create with the MSI's SDDL.
7. Leave `writing`. Record the action (`set_node_setting`, target `web.listen`, never the value). Schedule the restart and return `Ok`.
   The transport then sends the answer.

**The restart is scheduled, not run**: a `std::thread` sleeps the grace (`COMPONENT_GRACE`, 2 s, a field set by `with_component_grace`
so tests can choose it) and calls `ComponentControl::restart(Component::Bff)`. `components` becomes an `Arc<dyn ComponentControl + Send +
Sync>` so the thread can hold it. The outcome is a second action record (`restart_component`, target `private-ai-bff`, ok or the
service's message), because the call that asked for it has already been answered. Two saves within the grace give two restarts. That
does no harm (`RestartUnit` `replace` replaces a queued job, and the new process reads the newest file), so nothing deduplicates them.

- **systemd**: `restart` is `RestartUnit(unit, "replace")` and `try_restart` is `TryRestartUnit(unit, "replace")` on
  `org.freedesktop.systemd1.Manager` (https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html). Both return
  once the job is queued, so the thread does not wait for the bff's drain. The manager is root, so polkit is not asked.
- **SCM**: `restart` is `ControlService(SERVICE_CONTROL_STOP)`, then `QueryServiceStatus` polled until `SERVICE_STOPPED` within 30 s, then
  `StartServiceW`. A stop past the bound is recorded as a failure and the service is left alone (no kill). The old bff then keeps the old
  address and the file names the new one until its next restart: the rare case "What fails" already accepts. A service already stopped
  is only started. `try_restart` is the same, but only when the service is `SERVICE_RUNNING`.

**Why the answer reaches the browser.** The manager answers within milliseconds of the write. The bff is waiting on its D-Bus or pipe
call and answers the browser at once. The restart comes 2 s later. Two later steps also let the answer through: the bff's stop is
graceful (`serve.rs`: `with_graceful_shutdown` on SIGTERM, and the SCM stop control feeds the same future), and the old process exits
before the new one binds. `with_graceful_shutdown` is documented only as "prepares a server to handle graceful shutdown"
(https://docs.rs/axum/latest/axum/serve/struct.Serve.html). Whether it waits for a handler still waiting on the manager is not stated
there (unverified), so the grace is what the design relies on.

**What fails, as built.**

| Failure | Where it shows | State left | Way back |
| --- | --- | --- | --- |
| A refusal (rules 1 to 5, `Changed`) | 422 / 409 under the field, as NS4c | Nothing written, nothing restarted | Edit the value |
| The write fails (`Io`) | 502 / 503 as `manager_failure` | Old file (the rename is atomic), no restart | Retry |
| The address went away between the probe and the bind | The link does not answer | Linux: `Restart=on-failure` retries, then the start limit leaves the unit `failed`. Windows: the bff reports `Stopped` with the bind error (no failure action on a clean stop) | `pai node set web-listen <addr>` on the machine (the manager does not depend on the bff) |
| The restart fails (D-Bus or SCM error, stop past 30 s) | The link does not answer; the old address still does on Windows after a slow stop | New file, old process; `restart_component` failed in the journal | `systemctl restart private-ai-bff` / `Restart-Service private-ai-bff`, or the next boot |
| The manager dies within the grace | Same as above | New file, old process | Same |
| The new address is not reachable from this browser (a loopback address from a remote browser, a LAN IP the browser cannot route to) | The link does not answer from here | The bff runs where it was told | From a browser that can reach it, or `pai node set web-listen` on the machine |

**3. The bff: `PUT /api/settings/web.listen`.**

- The same route, guards and failure mapping as NS4b. One addition: when the manager answers `Ok` for `web.listen` and `value` differs
  from `expected`, the answer is **200 `{"url": "<url>"}`**, not 204. When they are equal, nothing moved: 204. The bff can tell the two
  cases apart without a reply field: the manager refuses `Changed` unless the file's line is `expected`, and writes nothing when `value`
  equals it. That empty `value` means `INSTALL_LISTEN` is known to the bff as well, through the `pai-core` constant.
- **The url** is a pure function `moved_url(new: SocketAddr, host: &str) -> String` in the bff, `host` being the request's `Host`, which
  the guard has already accepted:
  - a specific IP gives `http://<ip>:<port>/` (IPv6 in brackets);
  - the wildcard (`0.0.0.0`, `[::]`) gives the `Host`'s name or literal without its port, then `:<new port>/`. The new bff's guard
    accepts the same machine names and every literal (`origin.rs`).
  - A loopback address gives `http://127.0.0.1:<port>/` (or `[::1]`) whatever the `Host`. The fe tells the user when that is not this
    browser's machine.
- No new key from the bff. The sessions are in memory and die with the process. The cookie is per host, not per port (RFC 6265 section
  8.5, https://www.rfc-editor.org/rfc/rfc6265#section-8.5), so it is sent to the new port but names no session there: the sign-in page.

**4. The web UI ends on the new address (designer's brief, these are the architecture's constraints):**

- **Before the save**: a confirmation that names the new address and its url. It says so when the page's own host is not loopback and
  the new address is loopback ("this browser will lose the web UI; only a browser on the server can open it"), and when the new address
  leaves loopback for the wildcard or a LAN IP ("the sign-in will be on the network, over plain HTTP"). The user accepted plain HTTP on
  the LAN on 2026-11-17, so this informs and does not refuse. The bff refuses nothing on these grounds unless the user picks option (b)
  of question 1 below.
- **After a 200 `{url}`**: the app enters a terminal "moved" state. Every poll stops and the session-loss handling is switched off, so the
  dying bff's 401s and network errors do not fall back to the sign-in page or error banners. The page is replaced by one panel: the web UI
  is restarting on `<url>`, open it in a few seconds and sign in again. The link goes in the same tab, and the panel gives the
  `pai node set web-listen <old value>` line for the server as the way back.
- **No automatic navigation and no reachability poll.** The new origin is another origin. The fe could only probe it with an opaque
  `no-cors` fetch, and a browser's private-network rules may block or prompt for that (unverified, not checked here). Preference: a link
  the user follows is enough, and it is what the user asked for (2026-12-04: "shows a link to the new address").
- **A 204**: nothing changed, nothing to show beyond the section's clean state.

**5. Keys and texts.** No new refusal key: `node-listen-invalid`, `node-port-in-engine-range`, `node-listen-unavailable`, `address-in-use`,
`gateway-port-in-use` and `node-setting-changed` cover `web.listen`. The texts of `gateway-port-in-use` and `bff-port-in-use` (web and
`cli.toml`) are reworded to fit both pages: the component holds the port, and nothing else on the machine may share it on any address
(designer's wording). One rule, one key, as everywhere.

**6. `pai node set web-listen <value>`**: the same verb. After an `Ok` with a change it prints that the web service restarts in a few
seconds at `web_url(addr)` (`crates/cli/src/web.rs`, wildcard as loopback, the url `pai web` opens) as a `cli.toml` text. An empty value
prints the 23601 url.

**Trust boundaries** are those of the table below, unchanged. The one new act is the manager restarting a fixed unit
(`Component::Bff`, never a name from a caller), which it already may as root or LocalSystem. A stolen session can move the web UI and
cut the administrator off, which it could already do by changing the instances. The way back needs a shell on the machine and
`configure` (polkit with the user's own password, or the Windows `pai` token). Fails closed: every refusal writes nothing and restarts
nothing, and a restart that fails leaves the old process serving.

**Slices (test first, in order).**

- **NS5a, pai-core and the manager: the write and the real restarts.** `bff_cfg::INSTALL_LISTEN` (xtask importing it, its P4 tests
  unchanged), `judge_component_listen` generalised from `judge_gateway_listen`, `set_web_listen`, the held-address probe for both
  components, the grace thread over `ComponentControl::restart`, `restart_component` records. The systemd `restart` / `try_restart`
  (`RestartUnit`, `TryRestartUnit`) and the SCM ones (stop, wait, start) are type-checked on Windows. **Done when**, with the fake control
  and a temp data root:
  - with a long grace, `set_node_setting("web.listen", …)` returns `Ok` with `restart` not yet called; with a zero grace, `restart(Bff)`
    is called exactly once (waited for with a bound, no sleep);
  - a refusal (an address in the engines' range, the gateway's port, an instance's port named by its display name, a held port
    `node-listen-unavailable` from a listener the test holds), a stale `expected` and a value equal to the line each write nothing and
    call nothing;
  - an empty value writes `Listen = 127.0.0.1:23601`, keeping the file's other lines and comments;
  - a file with no `Listen` (the bff on 8590) moved to `0.0.0.0:8590` passes the probe while the test holds `127.0.0.1:8590`, and the
    same for `gateway.listen` on 23600;
  - a non-member and the gateway's account are refused with nothing written;
  - the `restart_component` record carries the outcome;
  - `DEFAULT_LISTEN` is still 8590.
- **NS5b, Windows file rights.** `ReplaceFileW` for an existing `bff.ini`, a create with the MSI's SDDL for a missing one. **Done when**:
  type-checked; CI's Windows run moves the address through `pai node set web-listen 127.0.0.1:23611`, then a plain user runs `pai web`
  and reads the new address (the DACL kept), and the bff answers on 23611. A CI run, coordinator's standing go-ahead.
- **NS5c, the bff and `pai`.** `moved_url`, the 200 `{url}` and 204 split, `settings_json`'s `web.listen` default 23601, and
  `pai node set web-listen` with its url line. **Done when**:
  - `moved_url` gives `http://192.168.1.5:23611/` for `192.168.1.5:23611` under any `Host`;
  - `http://aorus.lan:23611/` for `0.0.0.0:23611` under `Host: aorus.lan:23601`, and `http://[fe80::1]:23611/` under
    `Host: [fe80::1]:23601` with `[::]:23611`;
  - `http://127.0.0.1:23611/` for a loopback address;
  - the PUT answers 200 with that url when `value` differs from `expected`, 204 when it does not, and 200 with the 23601 url for an
    empty value;
  - the existing NS4b mappings hold for `web.listen`;
  - the CLI prints the url text and its strings lint passes.
- **NS5d, the web UI** (designer's brief first): the confirmation's two warnings, the terminal moved panel with the link and the way
  back, the polls stopped, the reworded `*-port-in-use` texts. **Done when** (Vitest, stubbed API):
  - the confirmation names the url;
  - the loopback-from-remote warning shows only for a non-loopback page host and a loopback target;
  - after a 200 no further request is sent, and a later 401 from a poll in flight does not show the sign-in page;
  - the panel's link is the answer's url;
  - a 204 shows no panel;
  - a 422 `gateway-port-in-use` shows its text under the field.
  - The UX check covers the panel at 320 px.
- **On this node** the real move is an action with a real effect: the coordinator's standing deploy covers the packages, not a move
  of the running web UI. Moving it needs the user's go-ahead.

### NS6 as designed on what NS4, NS5 and CM built (amended 2026-12-10, read at 02b6daf2)

This section replaces the `node.models-dir` row's "Applied by" and slice 6 below. It is built on what is already there:
`SetNodeSetting(As)` (PROTOCOL 9), `PUT /api/settings/{setting}` `{value, expected}`, `pai node show|set`, the Settings > System page
(read only, NS3b). The user's decisions of 2026-12-04 stand: `pai` members, through the manager.

**What exists that NS6 meets** (read at 02b6daf2):

- `Manager::set_node_setting` (`service.rs` ~2088) answers `Io(Unsupported)` for `node.models-dir`, the arm commented "NS6". The bff
  relays that as a manager failure. `set_engine_ports` (~2297) is the model to follow, since it is a `manager.ini` key with no restart:
  read, judge, compare `expected`, then `node_settings::apply` and `write_whole` at `POOL_MODE`.
- The value rule is already built and tested in `pai-core` (NS1, 42d9be94): `checks::node_models_dir` refuses an empty value, a value
  with surrounding space, a `;`, a `#`, a control character or a relative path (`node-models-dir-refused`), and a value that is not an
  existing folder (`node-models-dir-missing`, `is_dir`, so a link is followed). Both keys have `cli.toml` texts. Only the first has a
  web text (`api-node-models-dir-refused`, written for the read's reason).
- **No running instance uses the folder.** Since CM1, `run-instance` sets `LLAMA_CACHE` to `paths::instance_cache_dir()` over the
  folder (`launch.rs` ~363). The manager's render leaves `ModelsDir` out (`server_cfg::render_for(.., true)`). A model profile names
  absolute paths (CM decision 4). So `launch::instance_command`'s read of `[Node] ModelsDir` (~337) only feeds a value that is
  overwritten (CM1's review leftover). A change of the folder changes no argv, no render and no convergence digest.
- **What reads the folder: the manager, at each use** (`Manager::models_dir`, `service.rs` ~5868; no cache):
  - the picker's walk (`ModelFilesAs`, as root);
  - a download's staging and placement: the job captures the folder at its start (`download.rs` ~569, outside the jobs lock) and
    `finish_job` places, checks and writes the origin row against that captured folder;
  - `DiscardDownloadAs`, which re-reads the folder (~722);
  - the cache adoption at a Start or Restart;
  - the file delete's rule "only below the folder's four subfolders" (`remove_files.rs` ~138, ~242);
  - the origin read (`model-origins.ini` rows keyed by the path relative to the folder, ~631);
  - K1's projector check (`check_projectors`).
- A symlinked folder already works: `check_placed` canonicalizes both the folder and the file ("a link above it reads the same on
  both sides"), and the delete's walk starts at the folder as stored, refusing links only below it.
- The manager's and the instances' units have no `ProtectHome=` (`xtask/src/linux/system_files.rs` `manager_unit`, `instance_unit`;
  only the bff and the gateway have it). So a path under `/home` is visible to both, and the rights decide.
- The download, adoption and delete children run as the instance account `private-ai` with its groups (CM's privilege drop,
  `write_probe::probe_group_list`). The old `probe-write` child went with CM8a.

**1. What a save changes, and the answer.** Nothing restarts and no instance is listed. The answer is the plain success that
`node.engine-ports` gives: 204 from the bff, and `pai` prints the line it prints for `engine-ports`. There is no `{running, notConverged}` and no pending-restart
marker. The design's original "the answer lists the running instances" was written before CM1, when the folder was each instance's
`LLAMA_CACHE`; it no longer holds. From the next call on, the picker lists the new folder, a new download stages and lands there,
the adoption scans it, and the file delete is bounded by it.

**2. The files already in the old folder: nothing moves, nothing is deleted** (the user's assumption, kept). The manager never
copies, moves or re-permissions a model. A move could be 49 GB across filesystems, it would race the instances that map the files,
and a root move in folders others can write is the lever CM avoided. Each consequence below is accepted and is said on the page
(designer):

- A model profile whose `model`, `mmproj` or `model-draft` names a file in the old folder still loads. The paths are absolute, as long
  as `private-ai` can still read them.
- That file is no longer in the picker's list.
- Its Files list (`LinkedFilesAs`) reports the file `outside`. So a delete with files keeps it, and the administrator removes it by
  hand.
- Its origin no longer resolves, so the profile's read answers `origin: null`. The row stays in `model-origins.ini` (nothing prunes
  it) and resolves again if the folder is set back. One edge: a file in the new folder at the same relative path shows the old row's
  repository and commit until a download into the new folder replaces the row (accepted, rare: it needs the same
  `<category>/<org>/<repo>/<file>`).
- A partial of a stopped download in the old folder's `.pai-downloads/` is dropped by its job's discard. Each job keeps the folder it
  started in, and discard uses that folder, not the current one (rule 5).
- To move the models, the administrator moves the files by hand, then saves each profile's paths (or recreates the profiles).

**3. The checks, in order, under `writing`; each refusal writes nothing.**

1. An empty value removes the line, and the default folder applies at the next use (`paths::default_models_dir`, Linux
   `/var/lib/private-ai/models`). It is not probed. The default is the package's folder with the package's rights, and removing the
   setting must always be possible as the way back.
2. `checks::node_models_dir`: `node-models-dir-refused` or `node-models-dir-missing` (built).
3. No download running: `node-models-dir-busy` (new key, no value). The check and the write happen while the jobs lock is held,
   taken after `writing`. `start_download` moves its read of the folder inside its jobs lock, so a job either started before (and is
   running: refused) or reads the new folder. Lock order: `writing`, then jobs. The coder checks that no path holds the jobs lock while
   it waits for `writing`.
4. **The access probe**, as `private-ai` with its groups, through a new hidden subcommand `pai-manager probe-models-dir <path>`
   started with CM's privilege drop and a cleared environment. It lists the folder (`read_dir`), creates `.pai-probe-<16 hex>` with
   `O_CREAT|O_EXCL|O_NOFOLLOW`, then removes it. It is bounded at 5 s and killed past that (a hung network mount), which keeps it
   inside the bff's 15 s write bound. A failure or a timeout is `node-models-dir-no-access` (the folder, the account). The probe runs
   behind a seam (`ModelsDirProbe`, wired like `with_remove_child`), so the manager's tests use a fake. Decision 1 below covers what it
   requires.
5. `expected` against the file's own line: `Changed`.
6. The one line written (`node_settings::apply`, `write_whole`, `POOL_MODE`), and the action record (`set_node_setting`,
   `node.models-dir`, never the value of a refused path beyond its key's text, as for the addresses).

Also part of NS6a: `JobInner` gains the folder it started in, and `discard_download` removes the staging of that folder.

**Links and home folders.** A link to a folder is accepted and stored as typed, not canonicalized. The administrator's link is the
point (a stable name over a mount), and the code that compares paths already canonicalizes both sides (above). A path under a user's
home is not refused by name. The probe decides: a home `private-ai` cannot traverse fails it. What a home adds is an owner outside
`pai` who can plant or swap files there. Those files reach an instance only when a profile names them, and a `pai` member already
names any path. The manager's only root act in the folder is the bounded, read-only walk. Rejected: a deny list of trees (`/home`,
`/etc`, `/var/lib/private-ai`). It is incomplete by nature, and the probe already refuses the trees `private-ai` cannot write.

**What this grants that did not exist.** A `pai` member chooses where `private-ai` writes downloads and where the manager's file
delete (as `private-ai`) may act. Both are bounded by `private-ai`'s own rights. A `pai` member already chooses every llama-server
flag run as that account, so no right is added beyond that account's. Root still writes nothing in the folder; the probe child is
`private-ai`.

**Windows** (decision 2): `set_node_setting` answers `not-on-this-os` for `node.models-dir`, as CM's downloads, adoption and file
delete do. The reasons:

- The probe cannot run as an instance's virtual account (`NT SERVICE\llama.cpp_<id>`). Each instance has its own, and none can be
  logged on to from the manager.
- Without the probe, the LocalSystem walk would list files the instances cannot read.
- Every other user of the folder on Windows is refused today.

`GET /api/settings` still shows the value, and the hand edit of `manager.ini` stays the way to set it. Lifted with CM's Windows path.

**Trust boundaries** (the table above holds; this is what NS6 changes):

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Manager to the probe child | The manager starts it, as `private-ai` (setgroups, setgid, setuid in `pre_exec`) | A child that is not `private-ai` would judge the wrong rights: the drop is the same code as the download job's, and a drop that fails is a refusal | `node-models-dir-no-access`, nothing written |
| The folder's owner to the manager | Nothing (any folder `private-ai` can list and write) | Plant names the walk lists (root reads names, never contents); plant files a download is staged beside (the job writes as `private-ai`, links refused by `check_placed`) | the walk's bounds, `check_placed` |

**Slices** (each test first; Windows type-checked):

- **NS6a, the manager.** The `node.models-dir` arm, rules 1 to 6, the probe seam and its production child, the folder kept per job,
  the start's read inside the jobs lock, `not-on-this-os` on Windows, the two new keys in `checks.rs`, `Refusal::text` and `cli.toml`.
  **Done when** (fake service, fake probe, a temp data root):
  - a relative path, a `;`, a `#`, a missing path and a regular file are refused with their keys, with no probe call and nothing
    written;
  - the fake probe failing is `node-models-dir-no-access` naming the folder and `private-ai`, nothing written, and the probe is called
    once with the value;
  - a running fake download job is `node-models-dir-busy`, nothing written;
  - a stale `expected` is `Changed`;
  - a good value is written as one `[Node] ModelsDir` line with the file's other lines kept, and at once (no restart) `ModelsDir()`
    answers it and `ModelFilesAs` lists a `.gguf` placed in it;
  - an empty value removes the line with no probe call, and `ModelsDir()` answers the default;
  - a link to a folder is stored as typed;
  - with an instance running, the fake service records no call;
  - a job started before a change and stopped after it is discarded from its own folder's `.pai-downloads/`, the new folder untouched;
  - every call, done or refused, is one action line;
  - the production probe passes on a temp folder of the test user and fails on a 0555 one (skipped when run as root).
- **NS6b, the bff and `pai`.**
  - The bff: `node-models-dir-refused`, `-missing`, `-no-access` and `not-on-this-os` map to 422 with `field` `node.models-dir`, and
    `node-models-dir-busy` maps to 409. Success is 204.
  - `pai node set models-dir <path>` and `pai node set models-dir ""` (the `NodeSetting` enum's comment in `cli.rs` ~94 says NS6 adds it).
  - **Done when**: each mapping is pinned against the fake client, the CLI parses both forms and prints the refusal texts, and the
    strings lint passes.
- **NS6c, Settings > System's save** (designer's brief first): one section save as on Network (brief 55's pattern), the refusal under
  the field, `Changed` with a Reload, the empty value as Default. Before the save, the page says that files already in the old folder
  stay there and profiles keep their paths. New web texts: `api-node-models-dir-missing`, `-no-access`, `-busy`, and a Windows text
  for `not-on-this-os` here (the existing one speaks of downloads). The intro `settings-models-dir-intro` no longer says the instances
  read their files from the folder. **Done when** (Vitest, stubbed API): a 204 shows the new value read back; each 422 shows its text
  under the field; a 409 busy shows its text in the section's alert; the empty save sends `""`; the UX check covers the section at
  320 px.
- Docs (`crates/README.md` contract, `crates/bff/README.md`, `fe/briefs/api-contract.md`, the AGENTS.md line on the node's folder)
  after NS6c. The drawn views need no change: no new component, port or arrow (the manager already starts children as `private-ai`).

Waiting until asked: moving the models with the folder, an origin keyed by absolute path, a reason in `NodeSettings` for a folder
that has gone missing since it was saved, Windows (with CM's Windows path).

#### Decisions for the user (NS6, answered 2026-12-10: (a) to both)

1. **What the folder must allow `private-ai`.**
   - **(a) List and write, one probe, one refusal (recommended).** The folder is where downloads land (CM), so a folder the account
     cannot write breaks the page's Download later and far from the cause. Smallest: one key, no new answer field.
   - (b) List required, write only reported. The save succeeds with a `writable: false` in the answer and a note that downloads will
     fail. This allows a read-only share of models. It costs a field on the verb's answer, the bff and the page.
   - (c) Existence only, as designed on 2026-12-04. No child process, but an unreadable folder shows its files in the picker (root's
     walk) and fails at the instance's load, in the journal.
2. **Windows.**
   - **(a) Refused, `not-on-this-os`, until CM's Windows path (recommended).** The probe cannot run there, and nothing else uses the
     folder there yet.
   - (b) Allowed with the existence check only. Then the LocalSystem walk lists files that the virtual accounts may not be able to
     read.

### What `pai` gets

- `pai node show`: the four settings (value, effective, reason) and the gateway's installed, enabled, state.
- `pai node set web-listen|gateway-listen|engine-ports|models-dir <value>` (an empty string removes the line; `models-dir` with NS6b), through
  `SetNodeSetting`, refusals as `cli.toml` texts; `web-listen` prints that the web service restarts and the new url.
- `pai gateway on|off`, through `SetGatewayEnabled`. `pai key` stays as it is.

The CLI is also the recovery path of a web UI moved where its administrator cannot reach it.

### Trust boundaries

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Browser to bff (`PUT /api/settings/...`) | The session cookie, `Host` and `Origin` guards | With a stolen session: move the web UI (to the wildcard, onto the LAN in clear), turn the gateway on, point the models folder at any existing folder the instance account can list and write | 401 / 403 |
| bff to manager (`...As`) | The bff's uid / SID, the principal's `pai` membership at each call | A compromised bff: the same as a `pai` member, as for every `As` verb; no unit name, file or key outside the closed list | `NotAuthorized`, session ended |
| `pai` to manager | polkit `configure` / the `pai` token | A `pai` member: the same | refused, recorded |
| Manager to systemd / SCM | root / LocalSystem | Fixed unit names only | the call's error, the file already written (reported, not rolled back) |

**What this grants that did not exist.** Until now `bff.ini`, `gateway.ini` and `manager.ini` were edited by root or an Administrators
member only. With this step a `pai` member can expose the web UI and the gateway on the LAN (plain HTTP, as the administrator already
accepted for the web UI, 2026-11-17) and choose the folder the manager (root) walks for `.gguf` names and the instances read as
`private-ai` / their virtual accounts. A `pai` member already chooses every llama-server flag and model path, so the folder adds no read
the instance account lacked; the walk returns only `.gguf` names under the bounds of `ModelFilesAs`. `[Hf] ClientId`, `[Bff] Hosts`,
`gateway-keys.ini` and `hf.ini` are outside the list: a setting joins it only by a design change.

### Files on disk

- **Linux**: `0644 root:root` for all three (what the packages give `bff.ini` and `gateway.ini`); the manager writes them in place by
  temp plus `rename` in `/etc/private-ai/` (its `ConfigurationDirectory=`). `gateway.ini` is a conffile: once the manager edits it, a
  package upgrade that changes the shipped file meets dpkg's conffile prompt, as after any administrator's edit (the shipped file changes
  rarely: accepted, said in the docs).
- **Windows**: `bff.ini` keeps its own DACL: the manager writes the temp file and swaps it in with `ReplaceFileW`, which keeps the replaced
  file's DACLs ([ReplaceFileW remarks](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew)); a missing
  `bff.ini` (deleted by hand) is created with the MSI's SDDL set explicitly, never by inheritance. `MoveFileExW`'s page says nothing on whose
  DACL survives a same-volume replace, so it is not relied on. `manager.ini` inherits `config\`'s DACL (services read, users none), as
  the migration's fill does today. `gateway.ini` waits for GW8.
- A new models folder's rights are the administrator's: Linux, readable by `private-ai` (and writable for downloads); Windows, by
  `ALL SERVICES`. The manager does not set them: a root `chown` on a path a `pai` member names is a lever onto any folder. NS6
  probes them as `private-ai` before the save ("NS6 as designed on what NS4, NS5 and CM built").

### Slices (each test first; Windows type-checked, CI where named)

1. **NS1, pai-core, pure.** `checks::component_listen` (rules 1 to 4 over the record's ports, the range and the other component's port)
   and `node_settings` (the closed list, `apply(text, setting, value) -> String` over `ini::text::set_key`/`remove_key`, a missing section
   appended). Done when: `0.0.0.0:23601`, `[::1]:23601` pass; `host:1`, `:80`, `1.2.3.4:80`, `1.2.3.4:23620` (inside the range), the
   gateway's port, an instance's port on another IP are refused with their keys; a range holding the bff's port is refused; a file with a
   comment, a repeated `Listen` and no `[Node]` section each come back with one effective line and every other byte kept.
2. **NS2, `NodeSettings` on both transports, the `ComponentControl` seam (state, enabled), the client.** Done when, with fakes: the four
   values with a refused `ModelsDir` and `EnginePorts` answered with their reasons; no `gateway.ini` and a `not-found` unit answer
   `installed: false`; any local caller is answered, the gateway's account refused.
3. **NS3, the shell and Network, read** (designer's brief first): `GET /api/settings` (session-gated, `peek`, connects as the bff), the
   Settings entry with its three submenus, the Network page showing the three values read only. Done when: 401 with no session and no
   manager call; the page renders the three values and a refused one's reason. **The first slice the coordinator asked for.**
4. **NS4, `SetNodeSetting(As)` for `gateway.listen` and `node.engine-ports`**, protocol 9 (built), the probe behind a seam, `try_restart`, the
   action record, `PUT /api/settings/{setting}` `{value, expected}`, the two Network saves, `pai node show|set`. Done when: a non-member and
   the gateway are refused with nothing written; a stale `expected` is `Changed`; a busy port (a listener the test holds) is
   `node-listen-unavailable`, the same port at its current holder passes; no `gateway.ini` is `gateway-not-installed` with no file created;
   a gateway `active` is restarted once and an inactive one not; refusals reach the page as 422 with `field`.
5. **NS5, `web.listen`**: cut into NS5a to NS5d in "NS5 as designed on what NS4 built" above, which replaces this item.
6. **NS6, System: `node.models-dir`**: cut into NS6a to NS6c in "NS6 as designed on what NS4, NS5 and CM built" above, which replaces
   this item (its "a save answers the running instances" no longer holds since CM1: no running instance uses the folder).
7. **NS7, Gateway: `SetGatewayEnabled(As)`**, the page (on/off, state, `Source` shown read only), `pai gateway on|off`. Done when: on calls
   reset-failed, enable, reload, start in that order and off stop, disable, reload (a fake recording calls); `not-found` is
   `gateway-not-installed`; refused to a non-member. On this node: the user's go-ahead (it opens 23600).
8. Docs (README, `crates/README.md` contract, `crates/bff/README.md`, `fe/briefs/api-contract.md`, `installer/AGENTS.md`), the drawn views
   (the manager's new arrow to the bff's and the gateway's units).

Waiting until asked: `[Bff] Hosts` and `[Hf] ClientId` on these pages, an automatic rollback, the gateway's Windows service (GW8), a
director's node settings (step 14: the director forwards these verbs unchanged to the node, whose file wins: Part 2, decision 9).

### Decisions for the user (answered 2026-12-04: (a) to both)

1. **A move that leaves the web UI unreachable.** (a) **The probe before the write, no automatic rollback; the way back is `pai node set
   web-listen` on the machine (recommended)**: smallest, catches a wrong IP and a busy port. (b) Plus a revert by the manager when the new
   bff is not accepting on its address 15 s after the restart: catches a bind that fails late; one more thread and state in the manager.
   (c) A move confirmed from the new address: the manager reverts unless the new web UI is opened and confirmed within 60 s (as a display
   resolution dialog): also catches an address the browser cannot reach; a new verb and a timer across a restart.
2. **Who may change these settings.** (a) **`pai` members, as every other write (recommended; what the step asks)**. (b) `pai` members,
   but `web.listen` and the gateway's switch need the password typed again at the save: more friction for the two changes that open a port
   to the LAN.
3. **Decided (user, 2026-12-10, NS5): a move to a loopback address asked from a remote browser: (a), warn and allow.** (a) **Warn in the confirmation and allow
   (chosen)**. Closing the web UI to the LAN is a legitimate security act, and the way back is the one decision 1 accepted.
   (b) The bff refuses a loopback target when the request's peer (`ConnectInfo`) is not loopback (409, a new key). That makes a
   remote lock-out of this kind impossible, but closing the LAN then needs a shell on the machine. A LAN IP the browser cannot route
   to stays possible under both.

### Gateway keys from Settings > Gateway (brief 58 section 7 item 3, user 2026-12-10): designed 2026-12-10, decisions 3 (a) and 4 (a) taken by the user 2026-12-10, built 2026-12-10 (GK1 c79281ad, GK2a ea57f78a, GK2b, GK2c bc1669d6, GK2d 02b6daf2, GK3)

The Gateway page lists the gateway's API keys, creates one (its text shown once) and deletes one; only `pai key create|list|delete`
did that before GK2 (the page's keys line pointed at the shell, `settings-gateway-keys-command`). This lifted the "keys file stays out: secrets" line of
step 13f for the keys alone (that line no longer stands: the keys card is built): the page never reads or writes `gateway-keys.ini`, it calls the manager's key verbs, which keep the file.

**What exists (read 2026-12-10, at dfc2a8df).** Everything below the bff is built:
- The record `gateway-keys.ini` in `paths::system_config_dir()` (`/etc/private-ai/`, 0600 root; Windows `SECRET_FILE_SDDL`), hashes only
  (`[<id>]` `Name`, `Sha256`, `Created`, `CreatedBy`, at most 64: `pai_core::api_keys`), written under `writing` by temp plus rename
  (`crates/manager/src/manager/api_keys.rs` `write_records`). The key is `pai_<id>_<64 hex>`, 32 bytes of the OS source; nothing keeps its text.
- `CreateApiKey(As)`, `ListApiKeys(As)`, `DeleteApiKey(As)` on D-Bus and the pipe (GW2b, 374a61c8, PROTOCOL 5), guarded by `configure`; the
  `As` form passes `check_principal` (the bff's account, a well-formed name, a current member of `pai`). `CreatedBy` is the principal of an
  `As` call. The `pai-core` clients send the `As` form when they act for a principal (`client/dbus.rs` `acting()`, `client/pipe.rs` `guarded`),
  and a create reply that is no key is refused with a fixed text, never the body (`key_reply_refused`). Tests at both transports
  (`dbus_tests.rs`, `pipe_tests.rs`, `client/pipe_tests.rs`).
- Every call writes an action line, done or refused, with caller and principal (`service.rs` `action_line`): `CreateApiKey` and
  `DeleteApiKey` name the key's id only, never its text; `ListApiKeys` names the record.
- The gateway pulls the hashes in `GatewayConfig` every 5 s, so a deleted key is refused within 5 s of the manager answering.
- Refusal keys in `checks.rs` with texts in `cli.toml`: `api-key-name-invalid`, `api-keys-full [64]`, `api-key-unknown`,
  `api-key-record-invalid [field]`, `api-key-no-random`, `api-key-no-account`.

So the slice is the bff's three routes and the page. **No manager change, no new verb, no PROTOCOL bump**: the `As` verbs have been in the
protocol since 5, and the bff and the manager ship at one version (Linux packages pinned to `-core`, one Windows MSI).

#### Decisions

1. **Who writes the keys file: the manager, as the signed-in `pai` member through the `As` verbs (recommended, and built).** Other options:
   the bff writes the file (it would need a root file's write right and would hold hashes and the record: the one service facing the
   network becomes a secret's writer; rejected as for `bff.ini`, NS option C); `pai key` only (no change; the user asked for the page).
2. **The text is shown once and never again.** Already so by construction: the record holds a SHA-256 only (the reason, NIST SP 800-63B-4,
   is in "Authentication: API keys"). The create's 201 is the only place the text exists after the manager's answer. A lost answer (a 504,
   a closed tab) leaves a key listed whose text nobody has: the page re-lists after every create, error or not, and the administrator
   deletes that row. The bff never retries a create (a retry would make a second key).
3. **The text crossing the bff to the browser on plain HTTP.** On a LAN address the 201 body crosses the network in clear, as the sign-in
   password and the session cookie already do (the user accepted plain HTTP for the web UI, 2026-11-17: `crates/bff/README.md` "Running it").
   | Option | Protects against | Cost |
   | --- | --- | --- |
   | **(a) Allow, and say so at the create when the page is not on a loopback host (recommended)** | Nothing new; an honest note | One line of text, the page reading `location.hostname` |
   | (b) Refuse the create (409, a new key) when the request's peer (`ConnectInfo`) is not loopback | A passive reader of one create | Nothing real: that reader also has the administrator's cookie and password from the same link, signs in and makes a key of their own. Keys then need a shell or an SSH tunnel on a LAN install |
   | (c) Ask the password again at the create | A stolen idle session | The password crosses again in clear; more friction |
   (a): (b) blocks the use case on every LAN install and adds no protection over what the same link already gives away. The cure for (b)'s
   threat is TLS for the web UI, already on the list "waiting until asked".
   Beside it, whatever the option (choices, not measured): the 201 and the list carry `Cache-Control: no-store`; the bff writes no key text to
   its log (its error lines carry manager messages only, and the client's `Key` redacts in `Debug` and `Display`); the page keeps the text in
   component state only (no `localStorage`, no URL), drops it when the dialog closes, and offers Copy.
4. **What the list shows: id, name, created (UTC), created by.** Never the text, never the hash (the manager does not answer it). **Last
   used: not in this slice (recommended).** Only the gateway sees a key used (its request log names `key`, in the journal, which the bff's
   account cannot read). Options: (a) none now; (b) the gateway reports each key's last use to the manager (a new verb answered to the
   gateway's account alone, an in-memory map or a file, PROTOCOL 11), and the list gains `lastUsed`: one more verb, a write path from the
   gateway into the manager, and a timing signal per key; (c) the bff reads the journal: refused, it has no right and should get none.
   (a) until asked; (b) is the path then, and needs nothing of this slice changed (an added field).
5. **Revoke: `DELETE`, by id, any key, by any `pai` member.** The same rule as `configure` everywhere else: an administrator may delete a key
   another made. Effective within 5 s; requests already admitted run on (as designed for the gateway). The page asks to confirm, naming the
   key's name and id (designer).
6. **Audit: the manager's action record, unchanged.** Each create and delete is one line with `caller` (the bff's account) and `principal`
   (the signed-in user) and the key's id; a refused one too. The list's `CreatedBy` is the principal. The bff adds no log of its own.
7. **Windows.** The verbs and the record work on Windows today (the record is written with `SECRET_FILE_SDDL`), but no gateway reads it
   until GW8. The routes are the same on every OS (the record is the manager's, valid without a gateway, as `pai key` is); the page shows the
   keys card only while `GET /api/gateway/enabled` (GL1) answers `installed: true`, so Windows shows none until GW8, and a Linux node without the
   `-gateway` package shows none either (its keys stay reachable through `pai key`).

#### The routes (all behind a session, the `Host`, `Origin` and `Sec-Fetch-Site` guards as every write; each a `current` use that moves the idle deadline)

| Route | In | Answer |
| --- | --- | --- |
| `GET /api/gateway/keys` | | 200 `{"keys": [{"id", "name", "created" (unix seconds), "createdBy"}]}` in the record's order, through `ListApiKeysAs` on the read's bound |
| `POST /api/gateway/keys` | `{"name": <text>}` | 201 `{"id", "key"}` through `CreateApiKeyAs` on the write's 15 s; the page re-lists for the row |
| `DELETE /api/gateway/keys/{id}` | | 204 through `DeleteApiKeyAs` on the write's 15 s |

Refusals, in the bff's usual shape `{key, args}` (and `field` where a field is at fault): 401 `session-required` first, the manager not
asked; 400 `gateway-key-malformed` for a body that is not that object with one string, the manager not asked; 422 `api-key-name-invalid`
with `field` `name`; 409 `api-keys-full [64]`; 404 `api-key-unknown` on a delete (also for an `{id}` that is not 8 lowercase hex, which the
bff refuses without asking); 502 `api-key-record-invalid [field]` (the record is broken: the page shows the reason, every route fails until
root repairs the file); 503 `api-key-no-random`; 403 `session-not-administrator` ending the session; 503 `client-unavailable`, 504
`client-timeout`, 502 `client-other` as every write. `api-key-no-account` cannot reach the bff (an `As` call always names its creator) and
falls to 502 `client-other`.

#### Trust boundaries

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Browser to bff | Session cookie; `Host`, `Origin`/`Sec-Fetch-Site` guards (CSRF) | With a stolen session: make keys (up to 64) and delete every key, which stops every gateway client; read names and creators | 401; 403 ends the session |
| LAN between browser and bff | Nothing (plain HTTP, accepted) | A passive reader sees the key text of a create, as it sees the password and cookie | Decision 3 |
| bff to manager (`...As`) | The bff's uid / SID; the principal's `pai` membership at each call | A compromised bff: what a `pai` member can, as for every `As` verb; never a hash or another key's text (no verb answers one) | `NotAuthorized`, nothing written |
| Gateway to manager (`GatewayConfig`) | The gateway's account alone | Unchanged | Unchanged |

What this grants that did not exist: a `pai` member could already make and delete keys with `pai key` (polkit `configure`); the page gives
the same right through the web UI and so across the LAN. No new account, right or file.

#### Slices (each test first)

1. **GK1, the bff's three routes** (`crates/bff/src/`, beside `node.rs` `gateway_enabled_write`). Done when, with the bff's fake client:
   no session is 401 with no connect; each route connects as the session's user (the fake records the principal); a create answers 201 with
   the fake's key text and `no-store`, and a second fake reply that is no key is 502 with no text in the body; the list answers the rows
   with `no-store` and no hash field; each refusal key above maps to its status (name 422 with `field`, full 409, unknown 404, record 502,
   no-random 503), a malformed body and a malformed `{id}` are 400 and 404 with no manager call; `NotAuthorized` is 403 and the session is
   gone; a create whose bound runs out is 504 and is not sent twice.
2. **GK2, the keys card on Settings > Gateway** (designer's brief first, `fe/briefs/60-...`). Done when: the card shows only with
   `installed: true`; the list renders name, id, created (local time from UTC seconds), created by; a create shows the text once with Copy,
   and closing the dialog drops it (the test reads the DOM after close: no text); the note of decision 3 shows on a non-loopback host and not
   on `127.0.0.1`, `[::1]`, `localhost`; the page re-lists after a create that failed or timed out; a delete asks to confirm and re-lists;
   each refusal key has a text in `en_US.json`; the shell line `settings-gateway-keys-command` goes (or stays as a hint, designer's call).
3. **GK3, docs**: `crates/bff/README.md` route table and section, `fe/briefs/api-contract.md`, the drawn system view (the bff's arrow to the
   manager gains the key verbs), PLAN 13f's "keys file stays out" line rewritten.

Waiting until asked: last used (decision 4 (b)), a key's rename, expiry, per-key models, TLS for the web UI.

## Revisions that do not go stale on their own (defect 19d, `PLAN.md` step 19): designed 2026-12-04, not built

**What exists** (read 2026-12-04 at 8ccc6d6b). Three revisions guard the web saves:

- the server file and a server profile: `server::revision`, SipHash-2-4 of the whole text under a 16-byte key `getrandom` draws at
  each bff start (`crates/bff/src/lib.rs` `system_service`, `server.rs` `revision`), keyed so a revision is no offline oracle on
  `OpencodeApiKey`, which the text holds (commit ddaa95fc, "Saving the server file from the web" above, option A; the user accepted
  then one 409 and a Reload after a bff restart);
- a model profile: `model_profiles.rs` `section_revision`, the same keyed hash over `<file> LF <section text>` ((a) above);
- an instance profile entry: `instance_pool.rs` `revision`, an UNKEYED SHA-256 of the whole profile's own sections (IP4c).

Found by the tester's red tests: (1) the model save maps the manager's compare-and-swap `Changed` to 409 with no second look
(`model_profiles.rs` 289, the write at ~1395), though the page's own section may be untouched (another section saved between the
bff's read and its write: `defect19d_1c`); (2) the entry's revision covers every entry of its profile, so saving one entry makes
its sibling entries' pages 409 `stale-revision` (`defect19d_sibling_*`); (3) after a 409 the page can only drop its edits. A save
of ANOTHER section in sequence leaves a section's revision alone (`defect19d_1`, and `pai-core`'s `defect19d_a`/`_b`, all green).

The bff restart is not what makes a page 409 today: sessions are in memory (`session.rs` 83, "a restart signs everyone out"), the
save checks the session first, so the next save after a restart is 401 and the page gives way to the sign-in (`App.tsx` `signedOut`,
the edits unmounted). A per-start key matters only once a page outlives its session, which (3) may bring; the step's done-when asks
for a revision that survives a restart anyway.

**(a) The model profile revision.**

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. Unkeyed SHA-256 of the same input, `<file> LF <section text>`, lowercase hex** (as the entry's revision already is) | `sha2` is already the bff's (`instance_pool.rs`); one function changed; tests drop the key from their `rev` helper | A revision is a public function of the section's text. Every holder of one is a signed-in `pai` member who can read the whole file through the manager anyway; `models.ini` holds no withheld value (the Hugging Face token is the manager's account record, not a key of the pool). A hand-written secret key in a section would be guessable offline only from a leaked revision AND every other byte of the section, and only if it is short | **Chosen** |
| B. Keep the key, persist it (Linux `StateDirectory=private-ai-bff` 0700, a 0600 file; Windows an MSI folder writable by `NT SERVICE\private-ai-bff` only) | New writable state for a service that has none (`ProtectSystem=strict`), packaging on two OSes, Windows CI-only, backups carry the key, a rotation story | None for the oracle; more to build and to get wrong than the leak it closes | Rejected for the model pool; the way to go for the server file if ever needed (below) |
| C. The manager hashes (a verb answering a keyed revision with its own persistent key) | A new verb across D-Bus and the pipe (four files) and manager state | Same as B, one hop further | Rejected |

The server file and the server profiles keep their per-start keyed revision: they hold `OpencodeApiKey`, and a restart already ends
the session that could have saved them. When a page is made to outlive its session (the designer's call), B is the change for them;
nothing before.

**(b) One retry on `Changed`, in the bff.** On the manager's `Changed` (the whole file differs from the text the bff read), the save
reads the file again ONCE, recomputes the revision of its own section (model profile) or entry (instance profile) on the fresh text,
and: if it still equals the body's revision, applies the body's edits to the fresh text and runs the same checks and the same
`WriteFileIfAs` / `SetInstanceProfileModelAs` once more; if not, 409 as today (a real conflict). A second `Changed` is 409: the bound
is one retry, inside the save's existing write limit, so the user never waits longer than today. Safe because `Changed` means nothing
was written (the compare is the first thing under the manager's `writing` lock, `service.rs` `write_file_if`), so the retry is a
fresh write, not a replay; a limit that runs out before the retry's write is sent answers what a never-sent write answers (503), one
that runs out after it is sent what a sent one answers (504). A save whose answer is already given (the limit ran out while the first
write was in flight: 504) sends no retry: no write leaves the bff after its answer. Rejected: a section-scoped compare-and-swap in the manager (a new verb
in four files for a window of milliseconds the retry covers). The server file's save gets no retry: its revision is the whole file,
so a `Changed` there is always a real conflict.

**(c) A revision per instance profile entry.** The entry's GET and PUT use the SHA-256 of that entry's own bytes only (the profile id,
the model id and the entry's keys in the file's order: `own_bytes` cut to one entry), so a sibling entry's save, a server profile
switch and an added entry leave it alone. The entry PUT answers the entry's revision of the text read back after the write (as
today). The profile page keeps its whole-profile revision: none of its writes carries one (`InstanceProfilePage.tsx` 200), so nothing
compares it.

**(d) What the page gets to rebase.** Nothing new on the wire: a 409 stays `{key, args}`. The page that wants to keep its edits reads
the profile again (the GET it already makes), takes the fresh `revision` and the fresh values as its new base, and keeps the user's
edits on top; a key the user edited that also changed elsewhere is the designer's to show. Rejected: the fresh document inside the
409 (the model GET answers `usedBy`, `tags`, `engineAvailable`, which the save does not read: a second document builder on the write
path, for one round trip saved).

**Trust boundaries.** Unchanged: browser to bff (session cookie, same-origin guard), bff to manager as the signed-in user (`As`
methods). The retry is the same principal's same write, judged again by every manager check; it can only land what the body asked on a
section the page read unchanged. An attacker in the browser gains nothing: a revision now reveals a hash of text the same session
already reads. What fails closed: a re-read that fails, a changed own section, a second `Changed`, each a 409 or the read's own error,
nothing written.

**Slices (each test first).**

1. **B1, the model profile save (bff).** Unkeyed `section_revision`; the retry on `Changed`. Tests pin: the same section read through
   two routers with different keys gives the same revision (the restart); `defect19d_1c` (one `Changed`, own section unchanged: 200,
   both edits in the file, two writes asked); `Changed` twice: 409 `model-profile-changed-elsewhere`, two writes asked; `Changed` and
   the re-read shows the own section changed: 409, one write asked; another failure (`Unavailable`, `Invalid`) is not retried;
   `defect19d_1`, `_1b` and `pai-core`'s `defect19d_a`/`_b` stay green; the server read's revision still differs between two keys.
2. **B2, the instance profile entry (bff).** The per-entry revision and the same retry. Tests pin: `defect19d_sibling_*`; an entry's
   revision unchanged by a sibling's save and by a server switch, changed by an edit of its own keys; one `Changed` with the own entry
   unchanged retried to 200, twice 409 `stale-revision`; the 200's revision equals the next GET's.
3. **F1, the pages (web, after the designer's brief).** The model profile page and the entry page keep their edits after a 409 and
   rebase on a fresh read; `fe/src/Defect19d.test.tsx` plus the brief's criteria.

Docs after B2: `crates/bff/README.md` (the model revision is no longer keyed; the entry revision is per entry; the retry),
`fe/briefs/api-contract.md`.

## Unattended clients: the group `pai-automation` and the right `tune` (user, 2026-12-06): designed 2026-12-06, not built

Amended 2026-12-06 with the user's choices (`PLAN.md` step 20): their own account `emiliano` joins `pai-automation`; `tune` widened to
creating, copying and deleting model profiles and adding or removing a model in an instance profile; no lease.

**The problem** (user, 2026-12-06). An agent or a CI job on the node runs `pai` from a session that is not the active local one
(an SSH session, `loginctl` `Remote=yes`, as a member of `pai`) and every verb answers `NotAuthorized`: `control` is `yes` only in an
active local session and `auth_admin` otherwise (`polkit_policy()` in `xtask/src/linux/system_files.rs`: polkit applies
`allow_active` to "clients in active sessions on local consoles" and `allow_any` to every other client, polkit(8) "Declaring
Actions", read on this machine's polkit 127), and `configure` is `auth_self_keep` for `pai` (`polkit_rules()`), a password no agent
can type. So `pai bench run` (a sweep writes a key and restarts the instance per leg: `crates/app/src/bench/sweep.rs`), restarts and
config reads cannot run unattended. The user chose a framework feature over a hand-made polkit rule or account. The go-ahead per run
that `AGENTS.md` asks for stays a rule of the agents, enforced by their harness; this design gives the node an identity that can act
without a password, not a way around the go-ahead.

**What exists** (read at dca79540). Two polkit actions, `Action::Control` and `Action::Configure` (`crates/manager/src/manager/service.rs`
`Action`). `control` gates start, stop, restart, the instance file reads (`read_file`) and, asked quietly, `Devices`, `NodeInfo`,
`ModelFiles`, `ModelInfo`, `ProfileNames`. `configure` gates every write, among them `write_file`/`write_file_if` of `models.ini`
(`write_guarded`), `set_instance_profile_model` (the per-model entry a placement sweep writes, IP7b), and two READS a sweep needs,
`instance_profiles` and `instance_profile` (the entry's revision), besides boot, instance create and remove, server profiles, names,
tags, the HF account and the gateway keys. polkit's `subject.isInGroup` reads the user's groups with `getgrouplist(3)` at each check
(`push_subject`, `src/polkitbackend/polkitbackendduktapeauthority.c` in polkit-org/polkit), so a membership change counts at the next
call, as the manager's own `is_member` does. On Windows the pipe admits interactive users, Administrators, SYSTEM and the bff's service
SID and denies network logons (`PIPE_SDDL`, `crates/manager/src/manager/windows.rs`); `allowed` gives `control` to an interactive,
Administrators or `pai` token and `configure` to `pai` or SYSTEM. The record of who acted names the caller by its bus name or SID only
(`record_action`), not the account.

### Options for the identity

| Option | Cost | Risk | Verdict |
| --- | --- | --- | --- |
| **A. A group `pai-automation`, shipped empty; its members get `control` and a new narrow right `tune` with no password, from any session** | One group (sysusers, the MSI), one polkit action, rules lines, one `Action` variant, the Windows `allowed` arms and one pipe ACE | Every process of a member account acts without a prompt: it can restart instances and rewrite model profiles. Bounded by `tune` (below), revoked by removing the member, recorded with the account | **Recommended** |
| B. Option A with a dedicated account (`pai-agent`) as the only member | A's cost, plus an account the administrator makes and a way for the agents to run as it (`ssh pai-agent@localhost` with a key, or a sudoers line), and its own `settings.ini` and bench database | Only that account's processes get the rights, not the user's browser or editor; the key or sudoers line is itself a standing credential | A's code serves both; the user chose A on their own account `emiliano` (2026-12-06) |
| C. A bearer token the manager issues (`pai automation token create`), sent with each call | A new method family over every verb (as the `As` methods), a hashed record as the gateway keys, expiry, rotation | A third way to carry authority beside the transport's identity and the bff's principal; the token sits in a file the same account reads, so for the same account it adds nothing over A but expiry | Rejected now; expiry can come as the lease (below) |
| D. The bff's HTTP API with a token | bff routes for every verb the bench uses; `pai bench run` lives in `pai-app`, which talks to the manager, not the bff | The token crosses plain HTTP; the bff is the administrators' web UI, and would hold a right of its own for the first time | Rejected |
| E. Loosen the shipped defaults (`control` `yes` for `pai` in any session, `configure` without a password for `pai`) | Two lines | Every member, everywhere, loses the prompt for every write, server profiles and boot included | Rejected |

### The right: `tune`, not `configure`

`configure` lets a caller write a server profile (address, port, `Devices`, the instance's API key read unwithheld), create and remove
instances, switch boot, rewrite the web UI's and the manager's settings, the HF account and the gateway keys. A sweep or a preset tuning
needs none of that: it reads the instance's files, writes keys of a model profile or of an instance profile's per-model entry, puts them
back, makes and drops trial copies of a model profile, puts a model in an instance profile and takes it out, and stops and starts the
instance (scope widened by the user, 2026-12-06). So a third action, `org.privateai.manager.tune` (`Action::Tune`, defaults `no`/`no`/`no`
like `configure`), gates exactly these verbs of `service.rs`, on every transport (D-Bus, the pipe, `pai` and `pai-core`'s client reach
them through the same methods):

- `write_file` and `write_file_if` of `models.ini` (the file kind `config_file` resolves); every other file stays `configure`;
- `create_model_profile` and `create_model_profile_named` (a new section, or a copy when `from` names a profile: a copy is a create);
- `delete_model_profile` (the section only: see "Files on disk" below); its refusal while an instance profile lists the model
  (`model-profile-assigned`) is unchanged;
- `set_instance_profile_model` (an existing entry's keys), `add_instance_profile_model` and `remove_instance_profile_model`;
- the reads `instance_profiles` and `instance_profile`, which move from `configure` to `tune`.

Everything else stays `configure`: server profiles (create, copy, delete, write, name), boot, creating and removing instances, an
instance's address and its instance profile switch (`set_instance_address`, `set_instance_profile`, `set_instance_profile_server`),
creating, copying and deleting instance profiles, every name and tag (`set_model_profile_name`, `set_model_profile_tags`, the instance's
label and tags, the instance profile's name: labels an administrator reads, which a tuning needs not change, since a copy takes its name at
its create), the HF account, the gateway keys and the components' settings. `ReadFile` keeps asking `configure` quietly for the API key,
so a `tune` caller sees `OpencodeApiKey` withheld. The `As` path is unchanged: a principal needs a current `pai` member and no right of the
bff's, so the web UI's create, delete and entry routes behave as today.

**Files on disk.** `tune` deletes no file: no manager verb deletes a model file, and none is added. `pai model-profile delete
--delete-files` asks the manager to delete the section and then deletes the linked files in the client itself, as the calling account,
with that account's own rights on the folder (`run_model_profile_delete` in `crates/cli/src/cli.rs`, `linked_files::delete`): on Linux the
node's models folder is `2775 private-ai:pai` with a default ACL `group:pai:rwx` (`xtask/src/linux/system_files.rs`), so a member of `pai`
can delete there with or without `tune`, and a member of `pai-automation` alone cannot. A download likewise writes with the caller's own
rights. Recommended: keep it so; a manager verb deleting files would be a root delete of a path a caller names, for a want no step has.
`emiliano` is a member of `pai` (read 2026-12-06), so an agent on that account can already delete model files with plain `rm`; this
design neither adds nor removes that. An agent that must never delete model files needs an account outside `pai` (option B).

Who gets `tune`: a member of `pai-automation` (`YES`, checked first, so a member of both groups, as `emiliano` will be, gets no prompt), a member of `pai` (`AUTH_SELF_KEEP`, so a desktop member's model profile write
prompts as today, for the action `tune` instead of `configure`: one more kept authorization, not one more kind of prompt), nobody else
(`NO`). `control`: a member of `pai-automation` `YES`, everyone else the shipped defaults.

**The risk `tune` keeps** (weighed again for the widened scope, 2026-12-06). A model profile is llama-server's argv: a `tune` caller can
point `model` at any file the instance account `private-ai` (Windows: `NT SERVICE\llama.cpp_<id>`) reads, set any key the router accepts
(it refuses unknown keys, 415), and use every GPU; the device keys stay bounded by `model-profile-device-outside` and every content check
of `checks.rs` runs as for a member, creates and deletes included. The widening adds three things:

- **What an instance serves.** Adding a model to an instance profile puts a new model name on the instance's address (re-rendered at
  once, `affected`), and removing one takes a served model away. The address, port and API key stay out of reach, so the clients and
  their key are unchanged; the new model is still bounded by the content checks. Taking every model out is denial of service, which
  `control` (stop) already allows.
- **Downloads.** A created profile naming `hf-repo`, once listed, makes the instance download it into the node's models folder with the
  node's Hugging Face token (`launch.rs` sets `HF_TOKEN` for llama-server): disk fill and egress under the node's account, the token
  itself never read.
- **Loss of configuration.** A delete removes the section, and a remove the entry with its placement keys, with no copy kept: an
  administrator's tuned profile can be lost (never its model files, above). The record names the account, the verb and the id (AU3),
  not the text removed. Mitigation, a preference: the tuning agent copies a profile and tunes the copy, deleting only what it created; the
  manager does not enforce it (that needs a record of who created what, which can wait for a need).

It still cannot bind the instance to a new address, read the API key, create or remove an instance, switch boot, delete a file, or touch
another component. An attacker running as a member account gets the instance account's reach, the GPUs, the node's Hugging Face downloads,
denial of service by restarts and the loss of model profile sections. On the user's own account that is new only for writes and for remote
sessions: `control` is already `yes` to every process of the active local session, and the account is in `pai`, whose writes prompt today.

### What each side can do, and what fails closed

| Crossing | Authenticated by | An attacker there can | Fails closed |
| --- | --- | --- | --- |
| Member process to the manager (bus) | The bus's uid, polkit reading the uid's groups now | `control`, `tune` as above | Group missing or lookup failed: `isInGroup` false, the shipped defaults (`no` for `tune`) |
| Member process to the manager (pipe) | The token's groups, read at logon | The same | The group's SID not found at the manager's start: no ACE, the pipe refuses the token |
| Non-member, any session | as today | nothing new | as today |

Off by default: the group ships empty. Enabled by the OS administrator, as `pai` is: `sudo usermod -aG pai-automation <user>` (Linux,
counts at the next call), `Add-LocalGroupMember -Group pai-automation -Member <user>` (Windows, counts at the user's next logon, the
token). No `pai` command or web route adds a member: that would give the manager a verb that edits the OS group database, a root verb the
step 14 manager would have to hand to its helper. Revoked by removing the member (`gpasswd -d <user> pai-automation`); a site caching
NSS delays it by the cache's lifetime, as for `pai`. Later, not now: the web UI's node page listing the members (a read).

**Audit.** Every record of `record_action` gains `account=<name>` (Rust `{:?}` quoting, `-` when it does not resolve), from
`Authority::account_name`, which the gateway keys already use: the uid's name on Linux, the SID's account on Windows. Unattended actions
are then read with `journalctl -u private-ai-manager | grep 'account="<member>"'`; a dedicated account (B) makes them unmistakable.

**Windows** (type-checked only, the group checked in CI). The framework's MSI creates the local group `pai-automation` empty and never
removes it, as `pai` (`installer/AGENTS.md`); `TokenFacts` gains `automation_member`; `allowed` gives `Control` to it too and `Tune` to
`pai_member || automation_member || SYSTEM`. The pipe's DACL gains `(A;;0x12008b;;;<SID of pai-automation>)`, the SID looked up when the
manager builds the pipe (not in an MSI SDDL: the playbook's pitfall on a group the same MSI creates); the `NU` deny stays first, so a
remote pipe client is still refused. A scheduled task or a service-hosted CI runner logs on as batch or service, not interactive, which is
why the ACE is needed. Unverified: whether a Windows OpenSSH session's token carries `NETWORK` (S-1-5-2), which the deny ACE would refuse;
to check in a CI run before Windows is called done for SSH.

**Step 14.** Nothing moves to the helper: `tune` is checked like `control` and `configure`. The manager without root needs the
`org.freedesktop.policykit.owner` annotation on `tune` as on the other two (that design's polkit paragraph). Across nodes the group is a
node-local identity; a director's caller gets its rights by the director's design, not by this group.

**`pai bench run --db`.** Yes, add it, as `bench query`, `bench answer` and `bench publish` have it: `settings.ini` `BenchDb` points at
the repo's public `benchmarks/bench.db` on this machine, so an unattended run without a per-run database lands in the published file.
`--db <path>` overrides `BenchDb` for that run only and writes nothing to `settings.ini`. Not an architecture change; a `pai-cli` slice.

**No lease** (user, 2026-12-06). A lease (`pai automation allow --for <hours>`, a `configure` write of `[Automation] Until` in
`manager.ini`, the manager refusing `pai-automation` callers after it) would make the go-ahead expire on its own, at the cost of the user
acting on the node before each run. Not built; it stays additive to A if wanted later.

### Slices (each test first; Linux checked, Windows type-checked and CI)

1. **AU1, the right (manager).** `Action::Tune`, id `org.privateai.manager.tune`; the gates above. Done when `service_tests` with an
   authority granting only `Tune` show passing: a `models.ini` write and `write_file_if`, `create_model_profile_named` (new and with
   `from`), `create_model_profile`, `delete_model_profile` of an unlisted profile, `add_instance_profile_model`,
   `set_instance_profile_model`, `remove_instance_profile_model`, and the reads `instance_profiles` and `instance_profile`; and refused
   `NotAuthorized` with nothing written: a `server@<id>.ini` write, `create_server_profile_named`, `delete_server_profile`,
   `set_boot_enabled`, `create_instance`, `remove_instance`, `set_instance_address`, `set_instance_profile`,
   `create_instance_profile_named`, `delete_instance_profile`, `set_model_profile_name`, `set_model_profile_tags`, `set_hf_token`; a
   `delete_model_profile` of a listed profile is still `model-profile-assigned`; an authority granting only `Configure` is refused the
   `models.ini` write, the model profile create and delete and the entry add, set and remove (the action is `tune` now); `ReadFile` of a
   server profile answers withheld. The `As` forms of the create and delete still pass for a `pai` principal through the bff.
2. **AU2, the shipped policy (xtask).** `polkit_policy()` adds `tune` (`no`, `no`, `no`); `polkit_rules()` answers `control` `YES` and
   `tune` `YES` to `pai-automation`, `tune` `AUTH_SELF_KEEP` to `pai`, `NO` otherwise, the `pai-automation` test before the `pai` one, `configure` unchanged; `sysusers()` adds
   `g pai-automation -`. Done when the `system_files` tests pin the three texts (the group order included) and the `.deb`/`.rpm` stage carries them.
3. **AU3, the account in the record (manager).** Done when a record holds `account="alice"` for a caller the fake authority names, `-` when
   it names none, and a name with a quote or newline forges no second record.
4. **AU4, Windows.** The MSI group, `TokenFacts.automation_member`, `allowed`, the pipe ACE built from the looked-up SID. Done when unit
   tests pin `allowed` for each token kind and the SDDL text with and without the SID; type-checked; a CI install shows the group created
   empty and kept by an uninstall.
5. **AU5, `pai bench run --db` (pai-cli).** Done when a run with `--db <tmp>` writes its campaign there, the default database and
   `settings.ini` untouched.
6. **Deploy check (coordinator, after the standing deploy).** The user adds their account (`sudo usermod -aG pai-automation emiliano`,
   a machine-wide change the user runs). Then from an SSH session of `emiliano`, with no prompt: `pai instance list` and `pai server show`
   answer; a copy of a model profile is created and deleted again (self-undoing, no instance profile lists it); `pai server set --port <n>`
   is refused; the journal shows `account="emiliano"` on each line.

Docs after AU2 and AU4: `AGENTS.md` "Key conventions" (the group beside `pai`), `docs/build-packaging.md`, `installer/AGENTS.md`,
`crates/README.md` "Through the manager" (the third action and its verbs).

## A download the instance cannot write (`PLAN.md` bugs, user 2026-12-06): designed 2026-12-06, built (DW1 ea9c5aee, DW2 d7a8d963, DW3 da686c83, DW4 c6ad4bde, DW4b 528444ba, DW5 9fee209e, DW6 2297869f, DW7 93687fb7, DW6b 4ca56e57, DW6c 0957d233; Windows type-checked only; the warning and the probe retired by CM8, CM8b 00a033c0 and CM8a 6bed1b97, DW1's `DOWNLOAD_KEYS` and the probe's group list kept)

**The bug.** The instance on :8580 serves a model profile with `hf-repo` (Qwen4-35B-A3B). Its load answered 500, the journal
reading `get_repo_commit: error: failed to write file: /mnt/data/llama.cpp/models--ggml-org--Qwen4-35B-A3B-GGUF/refs/main`, then
`failed to load model ''`. The node's models folder (`manager.ini` `[Node] ModelsDir = /mnt/data/llama.cpp`, an ntfs3 mount then
owned by uid 1000 with umask 022) was not writable by the instance account `private-ai`. The save landed and only the load failed,
with a text no administrator can act on. The user has since remounted it group `pai` writable (`dmask=0002`, gid 970), and
`private-ai` is a member of `pai` on this node (`id private-ai`, read 2026-12-06; the shipped sysusers entry does not add it).

**What exists** (read at 89812d55).
- `LLAMA_CACHE` is the node's folder (`launch.rs`, "One models folder for every engine" (6), (7)). llama.cpp v1.1.1 puts every
  repository download under it as `models--<user>--<model>/{refs,blobs,snapshots}` (`common/hf-cache.cpp` `get_cache_directory`,
  `get_repo_path`) and every URL download (`model-url`, `mmproj-url`, `docker-repo`) as a file at its top (`common/common.cpp`
  `fs_get_cache_file`).
- **A cached repository is no pass.** Online, every load of a repository first asks the hub for the branch and writes its commit to
  `refs/<branch>` with a temporary file and a rename (`hf-cache.cpp` `get_repo_files` 302 calling `get_repo_commit` 228-292, which
  calls `fs_write_atomic`, `common.cpp` 920-941); a failed write answers an empty commit, so no file is listed and the load fails,
  even when every blob is already on disk. That is this bug's first line.
- The manager's render-based checks already skip a section holding a `FETCH_KEYS` key in `missing_model_files` (`service.rs`
  7473-7500): the engine downloads it, so the "file present" check has nothing to look at. That is where the new check goes.
- The router's `GET /models` row marks a failed load only with `status.failed = true` and `status.exit_code`
  (`tools/server/server-models.cpp` 2242-2245): the cause is in the journal only. Nothing in the manager or the bff reads `/models`.
- The manager is root on Linux and resolves an account's groups with `getgrouplist` (`accounts.rs` 238-251). The instance unit runs
  `User=private-ai`, `Group=private-ai`, `SupplementaryGroups=render video` and no file-system sandboxing (`system_files.rs` 226-232);
  systemd starts it with the user's groups from the group database plus those (systemd.exec(5), `User=` and `SupplementaryGroups=`).
  On Windows each instance is the virtual account `NT SERVICE\llama.cpp_<id>`, whose token exists only in its own service process.

**Where the check runs.** In the manager, the one party that knows the account, the folder and the render; the bff and `pai` relay
its keyed refusal and its instance state as they relay every other. A client check would know neither the account nor the folder's
real rights (the bff's unit is sandboxed, `ProtectSystem=strict`).

**How "the instance account can write" is tested.**

| Option | What it sees | Cost and risk | Verdict |
| --- | --- | --- | --- |
| A. The manager reads `stat`, the ACL and the account's groups and computes the answer | Mode bits and, if parsed, POSIX ACLs | Misses a read-only mount, NFS root squash and id mapping, FUSE, LSMs; re-implements the kernel; two rules to drift | Rejected |
| B. `access(W_OK\|X_OK)` in a child switched to the account | The kernel's permission check (modes, ACLs, read-only mount, LSM hooks) | access(2) itself warns that NFS may answer differently from the real call; still needs the child | Rejected for C, same cost |
| **C. A probe: a child switched to the account creates a file with `O_CREAT\|O_EXCL\|O_NOFOLLOW` and removes it** | What llama.cpp's first write meets, on any file system | One fork, two metadata operations, a 5 s bound; a killed child can leave one dot file | **Recommended (Linux)** |
| D. Windows: `AuthzAccessCheck` over a context built from the service SID plus a fixed list of groups (`AuthzInitializeContextFromSid` with `AUTHZ_SKIP_TOKEN_GROUPS`, then `AuthzAddSidsToContext`) | The DACL for the groups we guess the token holds | Microsoft calls a SID-built context less accurate than a token one ([AuthzInitializeContextFromSid](https://learn.microsoft.com/en-us/windows/win32/api/authz/nf-authz-authzinitializecontextfromsid), Remarks); the group list is unverified | Not now (below) |
| E. Windows: the same probe in `run-instance` at the launch, the virtual account itself, recorded in its state folder | Exact, but only at a start | A second mechanism, no answer at a save | Not now (below) |

**The probe (Linux).** `pai-manager probe-write <dir>...` is a hidden subcommand, like `save-slots`. For each folder in order it
creates `.pai-write-probe-<pid>-<n>` with `O_CREAT|O_EXCL|O_NOFOLLOW`, closes and unlinks it; it exits 0, or 1 printing the first
folder that refused and the errno. The manager spawns its own executable with a cleared environment, cwd `/`, and a `pre_exec` that
calls `setgroups(<getgrouplist(private-ai) plus render and video>)`, `setgid`, `setuid` in that order, the list computed before the
spawn so the closure only makes system calls. `Command::uid`/`gid` are not used: with `uid` set and no groups std calls
`setgroups(0, NULL)`, `CommandExt::groups` is nightly-only, and std runs the `pre_exec` closures after its own setuid
([CommandExt](https://doc.rust-lang.org/std/os/unix/process/trait.CommandExt.html); `do_exec` in
[library/std/src/sys/process/unix/unix.rs](https://github.com/rust-lang/rust/blob/master/library/std/src/sys/process/unix/unix.rs)),
too late for `setgroups`. The probe is bounded at 5 s and killed after it. **It fails closed**: a spawn error, a timeout, a missing
`private-ai` account or a non-zero exit all read "not writable", the manager logging the cause (errno, timeout) on its journal. The
child mirrors the unit's credentials, not a future sandbox: a unit change that adds `ProtectSystem=`/`ReadOnlyPaths=` must change the
probe too (one line in the unit's comment).

**What it probes.** For every model profile in a render holding a non-blank download key, the folders llama.cpp writes first:

- the node's folder itself (every download key);
- for `hf-repo` and `hf-repo-draft`, the nearest existing of `<folder>/models--<user>--<model>/refs`, `.../models--<user>--<model>`
  and the folder, the repository id taken from the value up to `:` and only when it passes llama.cpp's own shape (one `/`, no `..`,
  the `is_valid_repo_id` rule of `hf-cache.cpp`); a value that fails it probes the folder alone. This catches a repository folder an
  earlier download left owned by another user, while the top folder is writable.

`DOWNLOAD_KEYS = ["hf-repo", "hf-repo-draft", "model-url", "mmproj-url", "docker-repo"]` goes in `pai_core::checks` beside
`FETCH_KEYS` (which stays: the keys that replace `model`). The long spellings only, as the configurator writes them; llama.cpp also
takes `hf`, `hfr`, `hfd`, `hfrd`, `spec-draft-hf`, `mu`, `mmu`, `dr` as keys (`common/arg.cpp` 2573, 3062-3078, 4058), which no reader
of ours models (the same limit as every other key rule here). `hf-file` names a file inside `hf-repo` and is no source of its own.

**When, and refuse or warn.**

| Moment | What happens | Why |
| --- | --- | --- |
| A write that ADDS a download source to an instance's render (a model profile save, create or copy; an instance profile entry added; an instance's profile switched): a (model profile, key, value) triple in the new render that today's render lacks | **Refused** with `models-dir-not-writable`, nothing written | The save would only produce a load that fails; the same "adds" rule as `model-profile-model-missing`, a node fact, intrinsic (Convergence, "Model files present stay an intrinsic check") |
| A write that adds none (another profile's save, a key the download does not read) | Not probed, not refused, even when the folder is unwritable | A save beside a broken source is never blocked by it, as with a missing file |
| The manager's start render, every write's render, and each `Start`/`Restart` before the service manager is asked | Each instance whose render holds a download source is probed; a failure sets the instance's **`warning`** `{key: "models-dir-not-writable", args}`, a pass clears it | A folder becomes unwritable (a remount) or writable later; the start is NOT refused, since a router serves its other model profiles |

Already downloaded is no pass (llama.cpp writes `refs/` at each online load, above). `warning` is derived and kept in memory like
`converged`, never stored; it is not `converged = false`, because the render on disk is the one the profiles give. One probe per
distinct folder set per write.

**How the cause reaches the instance page.**

| Option | What the page learns | Cost | Verdict |
| --- | --- | --- | --- |
| **a. The instance's `warning`, from the check** | The cause, keyed, naming the folder and the account, before the load fails | One additive field on the pipe's state row and one sibling bus method (DW4) | **Recommended, this fix** |
| b. The router's `/models` `status.failed` and `exit_code`, read by the manager | Which model profile failed, not why | An HTTP read of each instance with its API key, and a poll | Not now |
| c. The journal's tail matched against llama.cpp's texts | The cause of known failures | Breaks at each llama.cpp release that rewords a line | Rejected |
| d. The instance's log lines shown to an administrator | Every cause, raw | The log consultation of "Monitoring and log consultation" (13d), accepted, not built | The general answer, later |

So the page shows this class of failure by its cause, and other load failures wait for 13d's log consultation (or b, if the user
wants which-model-failed sooner: a question below).

**Windows.** Not in this fix. The default folder `%ProgramData%\private-ai\models` grants ALL SERVICES (`S-1-5-80-0`, every
instance's virtual account) modify through the framework MSI ("One models folder" F4a), so only a folder the administrator names in
`manager.ini` can lack the right, and no Windows install has met a real machine. The check answers "writable" there (`cfg(unix)` probe),
type-checked. When needed, E is the honest one (the account itself), at the cost of answering only at a start; D is quicker but
guesses the token's groups.

**Trust boundaries.**
- The probe runs as `private-ai`, never as root: it can create only what the instance could, so it is no lever for a caller to write
  as root. Its paths are the node setting (root's file) and, under it, names built from a repository id that passed llama.cpp's shape
  rule, so a `..` in a model profile cannot point it elsewhere; its file name is the manager's, never a caller's, opened with
  `O_EXCL|O_NOFOLLOW`.
- Who can trigger it: whoever may write a model profile or an instance profile (`configure`, `tune`), and `control` through `Start`.
  Each call spawns at most one child per distinct folder set, bounded at 5 s, so a caller gains no more than a save already costs.
- The refusal and the warning name the folder and the account, which an administrator may read; the manager reads no file content.
- Fails closed: a probe that cannot run refuses the save and sets the warning.

**Strings.** One key for the rule, `models-dir-not-writable`, args `[model profile, instance, folder, account]`, in `checks.rs`'s list,
`Refusal::text`, `crates/core/strings/cli.toml` and `fe/src/strings/en_US.json` (`api-models-dir-not-writable`). The text names the
folder and the account and says what to do (give that account write access to the folder; on Linux, through the group `pai`), and
reads for both uses (a refused save, an instance that will fail to download). Wording: the designer's for the web, the coder's for the
CLI.

**Slices** (each test first; Linux; Windows type-checked).

1. **DW1 (`pai-core`).** `DOWNLOAD_KEYS`; a pure `download_targets(render, folder) -> Vec<(model profile, PathBuf)>` choosing the
   folders above (nearest existing ancestor, the repository shape rule); the key in the list, `Refusal::text` and both strings files.
   Done when: a section with each download key yields the folder; `hf-repo = a/b:Q4_K_M` yields `models--a--b/refs` when it exists,
   `models--a--b` when only that exists, the folder otherwise; `hf-repo = ../x` yields the folder alone; a section with only `model` or
   only `hf-file` yields nothing; the strings lint passes.
2. **DW2 (`pai-manager`).** The `probe-write` subcommand and the spawner behind a seam (`WriteProbe`, a fake in tests), the group list a
   pure function. Done when: the subcommand exits 0 on a writable temporary folder leaving no file, and 1 naming the folder on a 0555 one
   (skipped when the test runs as root); the group list is `getgrouplist` plus `render` and `video`, deduplicated; a spawn error and a
   timeout read not writable; no `Command::uid`/`gid` in the spawner.
3. **DW3 (`pai-manager`).** The refusal on both write paths (`check_contents` and `set_model_profile`, which renders from the new
   record text), the instance profile entry add and the profile switch. Done when, with the fake probe refusing: an e2e
   `set_model_profile` adding `hf-repo` is refused `models-dir-not-writable` with the four args and every file is byte-identical; a save
   of another profile while that source already stands lands; with the probe passing the same save lands; a write that adds no
   download source never calls the probe.
4. **DW4 (`pai-manager`, `pai-core` client, both transports).** The instance's `warning` (computed at the start render, after each
   write and in `Start`/`Restart`). The pipe's `ListInstances` row grows `"warning": {key, args}`, `null` when none, the client reading
   a missing field as `None`. The bus keeps `InstanceStates() -> a(sbssasb)` (a grown row would fail the whole decode against an older
   manager) and adds the sibling `InstanceWarnings() -> a(ssas)` (id, warning key, warning args; only instances with a warning), which the
   client merges by id and reads as no warnings on `org.freedesktop.DBus.Error.UnknownMethod`, as it reads `InstanceStates` (decided
   2026-12-06, the IP3c precedent; no `As` form, answered to any caller like `InstanceStates`). Done when: an instance whose render holds `hf-repo` reads the warning while the fake refuses and
   none after it passes and a `Start`; the `Start` still reaches the service control; both transports carry it.
5. **DW5 (`pai-bff`).** The instance rows answer `warning` (additive). Done when the list and the row carry it, null when none.
6. **DW6 (`fe`, the designer's brief first).** The Overview tile and the instance page show the warning's text beside the state. Done
   when the brief's tests pass and the UX check is green.
7. **DW7 (`pai-cli`).** `pai instance list` prints the warning under the row (a save's refusal already prints through the keyed text).
   Done when the fake manager's row with a warning prints that text.

**Deploy check** (coordinator, after DW4's standing deploy, self-undoing, no GPU): a real exclusive create and remove as the account,
`sudo -u private-ai sh -c 'set -C; f=/mnt/data/llama.cpp/.pai-deploy-check-$$; : > "$f" && rm "$f"'` (or the engine's own download
result on a load), agrees with `pai instance list` showing no warning; the journal shows no `probe-write` failure. Not `test -w`:
it asks access(2), which on this node's ntfs3 mount with `acl` answered "not writable" for `/mnt/data/llama.cpp` (emiliano:pai
`drwxrwxr-x`, `private-ai` in `pai`) while the probe's real create and the engine's earlier downloads there succeeded (seen
2026-12-06; access(2) itself warns the answer can differ from the real call, [access(2)](https://man7.org/linux/man-pages/man2/access.2.html) NOTES).

No drawn view changes: the probe is a child of the manager, no new component, port or account.

## An instance serves only its own model profiles (`PLAN.md` bugs, "every instance lists every cached model"): designed 2026-12-06, option G chosen by the user 2026-12-06, not built

**The bug** (seen 2026-12-06 after the `dedup-cache-models` restart, 239eb181). The embedder instance 39740683 on :8581 lists its
own `Qwen3-Embedding-0.6B-Q8_0` and also `ggml-org/Qwen4-35B-A3B-GGUF:Q8_0`, a repository another instance downloaded. A request
naming it makes that router load 49 GB onto GPUs another instance fills: an OOM, or an eviction of the other instance's model.
**Also required** (user, 2026-12-06): deleting a model profile asks whether to delete its linked files too, on the web as `pai`
does (`model-profile delete --delete-files`), since with no cache folder that is how a download's files go.

**What exists** (read at c7c433dc, llama.cpp v1.1.1 in `build-linux/llama.cpp`).
- Every instance's `LLAMA_CACHE` is the node's one models folder (`launch.rs` 211, "One models folder for every engine"); the
  engine's `-hf` loads download there as `models--<org>--<repo>/{refs,blobs,snapshots}`. On this node one such folder exists,
  `/mnt/data/llama.cpp/models--ggml-org--Qwen4-35B-A3B-GGUF` (49 GB: three model shards, `mmproj-...Q8_0.gguf`,
  `mtp-...Q8_0.gguf`, snapshot links into `blobs/`, owner `private-ai`), used by the profile `1ffa699d` (`hf-repo =
  ggml-org/Qwen4-35B-A3B-GGUF:Q8_0`, `hf-repo-draft = ggml-org/Qwen4-35B-A3B-GGUF` with `model-draft =
  mtp-Qwen4-35B-A3B-Q8_0.gguf` as the draft's file name, no `mmproj` key: the engine pairs the projector itself).
- The router builds its model list from the cache first, with no switch (`tools/server/server-models.cpp` `load_models` 740-790;
  `tools/server/README.md` "Model sources"), at the start and at every reload. `dedup-cache-models` only marks an entry hidden
  when a preset of the SAME router resolves to the same file (794-830), and a hidden entry is still loaded on request
  (`server-models.h` 88).
- The cache is read only where it exists: `hf_cache::get_cached_files` returns nothing for a missing folder (`common/hf-cache.cpp`
  405-409), and `LLAMA_CACHE` is used only by downloads (`hf-cache.cpp` `get_cache_directory`, `common.cpp` `fs_get_cache_file`,
  which creates the folder, 1017-1026).
- The router's own download API writes the cache: `POST /models` downloads into it, `DELETE /models` deletes a cache entry, an
  unfinished download or any repository's sidecar (`server-models.cpp` 2366-2437, 1526-1570, 723-734); `unfinished-downloads.json`
  sits at the cache's top (579-581). Anyone who reaches an instance's port can use them; the framework never does.
- `pai`'s own download (`crates/app/src/hf.rs`, header "The transfer" and "Where the files go") already does what option G needs:
  llama-server's router download child (`LLAMA_SERVER_CHILD_ROLE=download`, progress lines on stdout, cancel by EOF keeping the
  partial for a resume), a staging `LLAMA_CACHE` inside ModelsDir, and a move by rename into `models/`, `mmprojs/`, `mtps/`,
  `dflashs/` under `<org>/<repo>/`. It is `pai-app`'s, which the manager cannot link. `linked_files.rs` (also `pai-app`) holds the
  delete rules: keep by default, a file another profile links is refused unless `--even-if-shared`, a split model is one entry,
  empty folders go only below the four subfolders.
- The web's create from Hugging Face writes `hf-repo` (`ModelProfileSource::Hf`, `crates/core/src/client.rs` 383) and the engine
  downloads at the first load; DW1 to DW7 ("A download the instance cannot write", above) warn when the instance account cannot
  write where that download lands. `DELETE /api/profiles/model/{id}` removes the section only (`crates/bff/README.md` "The create
  and the delete").
- Nothing of ours surfaces the foreign entry: the gateway routes only rows with source `preset` that the manager lists for that
  backend (`crates/gateway/src/probe.rs` 166-173); the manager, the bff and the fe never read an instance's `/models`.

**Upstream** (checked 2026-12-06 with `gh`): no switch at v1.1.1; #20680 (`hidden`), #24434 (`--models-preset-only`: "will break
the model download API"), #27510 (`no-cache-models`, "discussion first") were closed. Sources:
https://github.com/ggml-org/llama.cpp/pull/24434, https://github.com/ggml-org/llama.cpp/pull/27510,
https://github.com/ggml-org/llama.cpp/issues/18609.

**Options.**

| Option | Cost and risk | Verdict |
| --- | --- | --- |
| A. Patch `0008-router-cache-models`: a preset-only `cache-models = false` in `[*]` skips the cache source and refuses `POST`/`DELETE /models` | One small patch to keep; an unknown key fails the start on an unpatched engine, so `LLAMA_CPP_REVISION` 5 and a framework that requires it; keeps `hf-repo` and the engine's download | The architect's recommendation; **not chosen** (user, 2026-12-06, for G) |
| B. A per-instance `LLAMA_CACHE` used for downloads | Each instance downloads its own copy; the models folder listing and the probe look at the wrong folder | Rejected |
| C. `--offline`, `--models-dir` | Neither removes the cache source | Rejected |
| D. A patch switched by an environment variable | Fails open on an unpatched engine | Rejected |
| E. Hide instead of skip | A hidden entry still loads | Rejected |
| F. Delete the cache's manifests before each start | Races every download | Rejected |
| **G. The manager downloads into a staging folder and moves the files into the framework's layout; profiles name files (`model =`); every instance's `LLAMA_CACHE` is a folder that does not exist and that it cannot create** | The engine's own per-load download, its progress in `/models` and its following of a repository go; the manager rewrites `hf-repo` profiles once; `hf.rs`'s download moves into `pai-core`; DW3 to DW7 retire | **Chosen** (user, 2026-12-06) |

**Decision (G).**

1. **No instance sees a cache.** Under the manager, `run-instance` sets `LLAMA_CACHE` to a fixed path that does not exist, inside a
   folder only root (SYSTEM) can write: `/var/lib/llama.cpp/no-cache` on Linux (`/var/lib/llama.cpp` is root's, 0755, by the
   engine's tmpfiles), `%ProgramData%\private-ai\no-cache` on Windows (the protected DACL of `MachineDataRoot`: SYSTEM and
   Administrators full, Users read). The router lists no cache entry whatever the models folder holds, so no `models--*` folder can
   reach any instance, today's included. `POST /models` fails at its first write (the folder cannot be created) and `DELETE /models`
   finds no cache entry: both closed without a patch. A section that still names a download key then fails its load (closed, the
   journal naming the folder) instead of downloading. `paths::instance_cache_dir()`; `launch.rs` keeps `LLAMA_CACHE = ModelsDir`
   for `pai`'s own spawn (macOS). Unverified until CM1's check: that a router with a model loaded by `model =` writes nothing to
   `LLAMA_CACHE`.
2. **The manager downloads.** The download child and the placement move from `hf.rs` into `pai-core` (`pai_core::hf_download`:
   the child protocol, staging, resume, the move, the target-conflict rule, `mmproj_target_name`, `model_scan::Category`); `pai-app`
   re-exports them, so `pai model-profile download` keeps working unchanged. The manager runs a job through a hidden subcommand
   `pai-manager download-job`, started with DW2's privilege drop (`setgroups`/`setgid`/`setuid` to the instance account
   `private-ai` in `pre_exec`, cleared environment plus `HF_TOKEN` when the node has one, M5g), so nothing root does ever writes
   into the models folder, which `pai` members and the instance account can write (a planted link would otherwise turn a root
   rename into a write anywhere). Its staging is `<ModelsDir>/.pai-downloads/` (inside ModelsDir so the move is a rename, dotted so
   no scan lists it; not `pai`'s `.hf-staging`, which belongs to a desktop user). One job at a time on the node.
3. **When the move happens.** In the job, after the download child has exited and before any profile names the files, so no process
   holds them open or mapped: the Windows rename of a mapped file cannot arise.
4. **The profile.** At the job's success the manager creates the model profile itself (the job carries its name), with
   `model = <first shard>`, `mmproj = <placed projector>` when one was fetched, `model-draft = <placed drafter>` and `spec-type`
   (`draft-mtp`, `draft-dflash` or `draft-dspark`, as `-hf` would set it) when one was fetched, absolute paths as today's sections
   write them. It lands in the pool listed by no instance profile, as a create does today. Before writing, the manager checks each
   path the job reports is a regular file (no link) below ModelsDir's four subfolders. A new profile is never written with `hf-repo`.
5. **Where it came from.** The router refuses an unknown key, so the origin cannot be a key of the section. The manager keeps
   `model-origins.ini` in the engine's config folder (written by the manager only, like `model-tags.ini`): one section per placed
   model file, its path relative to ModelsDir, holding `repo`, `tag`, `commit` (the snapshot the job fetched) and `sidecars`.
   Keyed by file, not by profile, so a rename, copy or delete of a profile needs no prune; a row whose file is gone is ignored on
   read and dropped at the next write. A model profile's read answers `origin {repo, tag, commit}` when its `model` has a row
   (additive). An update offer (a newer commit) is later work.
6. **No more download keys in a write.** Every model profile write through the manager (create, save, entry) is refused when a
   section holds a key of `checks::DOWNLOAD_KEYS` (`hf-repo`, `hf-repo-draft`, `model-url`, `mmproj-url`, `docker-repo`) or
   `hf-file`, with the new keyed refusal `model-profile-download-key` ("download the model first"). It replaces DW3's
   `models-dir-not-writable` refusal at a save. `ModelProfileSource::Hf` is refused the same way.
7. **The one-time adoption** (the rewrite the user accepted). Under the manager, for each `models--<org>--<repo>` directly in
   ModelsDir, run as the instance account through the same hidden subcommand (`pai-manager adopt-cache`): read `refs/main`, list
   `snapshots/<commit>/`, resolve each link to its blob inside that repository's own `blobs/` (anything else refused), and rename
   the blob to `<category>/<org>/<repo>/<snapshot name>` (the projector keeps its name: the per-repo folder already keeps two
   repositories' projectors apart). A target already present at the same size counts as moved; any other size, a partial
   (`.downloadInProgress`) or a failed rename leaves that repository whole and is logged. When every file is placed, the
   repository's folder and its `.locks/` entry go. Then each pool section naming the repository is rewritten: `hf-repo = R:TAG`
   becomes `model =` the first shard the tag selects (`pai_core::hf`'s mirror of llama.cpp's rules), plus `mmproj =` the projector
   those rules pair, when the section has none; `hf-repo-draft` with `model-draft = <file>` becomes `model-draft = <placed path>`;
   `hf-file` and `hf-repo-draft` go; an origin row is written. A section the rules cannot resolve stays and is logged. It runs at
   the manager's start and before each `Start`/`Restart`, and only for repositories that no RUNNING instance's render names, so a
   router never meets a moved file under an old preset (with `--models-max 1` a swap would reload it and download 49 GB again) and
   Windows never renames a mapped file. Renames only: the 49 GB are not copied. On this node: the three shards to
   `models/ggml-org/Qwen4-35B-A3B-GGUF/`, the projector to `mmprojs/...`, the drafter to `mtps/...`, `1ffa699d` rewritten.
8. **Deleting a profile with its files.** A new verb `DeleteModelProfileWithFilesAs(principal, id, roles, even_if_shared)`
   (`configure`; the plain `DeleteModelProfileAs` stays as it is), and a read `LinkedFilesAs(principal, id)` answering each file
   the section links: role (`model` with every shard, `mmproj`, `draft`), path, size, the other profiles that link it, and whether
   the manager may delete it. The rules are `linked_files.rs`'s, moved to `pai-core` over raw sections: keep by default; a file
   another profile links is refused before anything is deleted unless `even_if_shared`; a split model is one entry; empty folders
   go only below the four subfolders. One rule stricter than `pai`'s: the manager deletes only below ModelsDir's four subfolders; a
   linked file elsewhere is kept and reported `outside`. Order: the existing refusals (`model-profile-assigned` while an instance
   profile lists it), the shared check, the section, then the files, as the instance account through `pai-manager remove-files`
   (the same drop, so root never deletes in a folder others can write); a file that fails is reported and does not bring the
   section back. Its origin rows go with it. Download staging: a profile exists only after its job succeeded and the job removes
   its staging then, so no staging belongs to a profile; a failed or cancelled job's partials are dropped with the job
   (`DiscardDownloadAs`), not with a profile.
9. **The bff.** `POST /api/downloads` (repo, the candidate's file, the sidecar kinds, the profile's name) answers 202 with the job;
   `GET /api/downloads` the jobs (state, per-file bytes, total, the error key, the new profile's id when done); `DELETE
   /api/downloads/{job}` cancels (the partial kept) or, with `?discard=1`, drops a stopped job's partials. `GET
   /api/profiles/model/{id}/files` relays `LinkedFilesAs`; `DELETE /api/profiles/model/{id}?files=model,mmproj,draft` calls the new
   verb when `files` is present (the plain verb otherwise), answering `{running, notConverged, removed, kept, failed}`; the web
   never sends `even_if_shared`: a shared file is shown as in use by the profiles that link it and cannot be ticked (decided, user,
   2026-12-06). All as the signed-in user's `As` methods, the session rules of the pool.
10. **DW1 to DW7 and the dedup key.** No render carries a download source any more, so DW3's refusal is replaced by (6) and DW4 to
   DW7's warning has nothing to report: they retire in CM8 (the bus's `InstanceWarnings` may go: the client already reads
   `UnknownMethod` as no warnings). DW1's `DOWNLOAD_KEYS` stays (rule 6); `download_targets` and the `probe-write` subcommand go,
   their privilege drop kept for the jobs. A job that cannot write its staging or a target fails with the existing key
   `models-dir-not-writable`. `dedup-cache-models` has nothing left to hide (no instance sees a cache); it goes in CM8 too, with
   the restart CM8 needs anyway, not before.
11. **Security.** Before: any client of an instance's port could load any model in the models folder, download into it and delete
   another instance's files. After: it loads only what its render names; `POST`/`DELETE /models` reach a folder that does not exist.
   Downloads and deletions run as the instance account, never root; the manager writes only the pool and its records. The origin
   record is the manager's alone; the bff reads it through the profile read.
12. **What is lost** (accepted by the user): the engine's download at the first load and its progress in `/models` (replaced by the
   job's progress), following a repository (an update offer is later work, from the origin's commit), a resume across a manager
   restart only as `hf.rs` resumes (the partial in staging, a new job of the same files).
13. **Windows.** Rule 1 applies (the no-cache folder), rule 6 too, so Windows instances list no cache entry and no section downloads.
   The job, the adoption and the file deletion would run as LocalSystem in a folder every instance account can modify (`ALL
   SERVICES`, `EngineDataModels`), where a planted junction turns a SYSTEM write or delete into one anywhere; dropping to an
   instance's virtual account is not available outside its service. Decided (user, 2026-12-06): on Windows the three verbs answer
   the keyed refusal `not-on-this-os` until designed (the "Windows not now" of DW), the section delete working as today.

**Slices** (red first, in order; each a commit the coordinator plans test first).
1. **CM1 (`pai-core`, `pai-manager` `run-instance`).** `paths::instance_cache_dir()` and `LLAMA_CACHE` set to it for instances
   under the manager. Red: the instance's env names it on both OSes; `pai`'s own spawn still names ModelsDir. Done when: those pass,
   and the built router (from the build tree, loopback, a temporary preset with one local `model =` entry, `LLAMA_CACHE` at a
   missing path under a root-owned folder, a `models--a--b` folder elsewhere) lists only the preset entry, answers `POST /models`
   with an error and creates nothing. **Must not deploy before CM5 has run on the node**: with it, `1ffa699d`'s next load fails.
2. **CM2 (`pai-core`, `pai-app`).** Move the download child, staging, placement and `linked_files`' rules into `pai-core`, the
   staging folder a parameter; `pai-app` re-exports. Red: the moved tests run in `pai-core`; `pai model-profile download` and
   `delete --delete-files` tests unchanged and green. Done when: those pass, no behaviour change.
3. **CM3 (`pai-manager`, both transports, `pai-core` client).** `pai-manager download-job` as the instance account; the verbs
   `StartDownloadAs`, `DownloadsAs`, `CancelDownloadAs`, `DiscardDownloadAs` (`configure`); the profile created at success with its
   origin row (`model-origins.ini`); one job at a time (`download-busy`). Red: against a fake download child, a job reports
   progress, places the files, creates the profile with `model`/`mmproj`/`model-draft`/`spec-type` and the row; a path reported
   outside the subfolders or a link creates nothing; a second job is refused; a cancel keeps the partial; the child runs with the
   account's ids (the test skipped as root, as DW2's); on Windows the four verbs answer `not-on-this-os`. Done when: those pass on both
   transports.
   **CM3b (`pai-manager`, both transports, `pai-core` client)**, its own commit after CM3: `pai-manager remove-files` as the instance
   account; the verbs `LinkedFilesAs` and `DeleteModelProfileWithFilesAs` (`configure`), decision (8). Red: the read answers each
   linked file's role, path, size, users and deletable; the delete removes the picked files and the empty folders below the four
   subfolders, its origin rows with them; a file another profile links is refused before anything goes unless `even_if_shared`; a
   file outside the subfolders is kept as `outside`; `model-profile-assigned` still refuses first; a failed file is reported and the
   section stays removed; on Windows both verbs answer `not-on-this-os`. Done when: those pass on both transports.
4. **CM4 (`pai-manager`, `pai-core` `checks.rs`, strings).** Rule 6: `model-profile-download-key` on every model profile write and on
   `ModelProfileSource::Hf`. Red: a create, a save and an entry save holding each key are refused, a section without them passes.
   Done when: those pass. (`pai`'s and the web's HF create stop working until CM6 and CM7 land: plan CM4 to CM7 as one deploy.)
5. **CM5 (`pai-manager`).** The adoption (`pai-manager adopt-cache`), at start and before `Start`/`Restart`, skipped for
   repositories a running instance's render names; `not-on-this-os` on Windows. Red, on a temporary ModelsDir holding a fixture repository (links into
   `blobs/`): the files land in the layout, the repository folder and its lock go, a section's `hf-repo`/`hf-repo-draft` become
   paths, an origin row is written; a partial, a size conflict, a link outside `blobs/`, a running instance each leave the
   repository and its sections whole; a second run changes nothing. Done when: those pass. Its deploy moves the user's 49 GB
   folder (by rename) and rewrites `1ffa699d` (go-ahead given, user 2026-12-06); stop the instance on :8580 before it, or the adoption
   waits for its next `Start` through the manager.
6. **CM6 (`pai-bff`, the contract).** The download routes, the files read, the delete's `files` query, `origin` on the profile
   read. Red: each route's statuses against the fake manager; the delete without `files` calls the plain verb. Done when: those pass.
7. **CM7 (`fe`, the designer's brief first).** The New model profile form's Hugging Face pick starts a job and shows its progress
   instead of saving `hf-repo`; the delete dialog lists the linked files (cleared ticks, a shared file shown in use and not
   tickable, an outside file shown kept) and reports what went and what failed; the profile page shows the origin. Done when the
   brief's tests pass and the UX check is green.
8. **CM8 (`pai-manager`, `pai-core`, `pai-bff`, `fe`, `pai-cli`).** Retire DW3 to DW7's warning (rows, `InstanceWarnings`, the bff
   field, the fe text, `pai instance list`'s line), `download_targets`, `probe-write`, and `dedup-cache-models` in the render. Red:
   the pins of those behaviours replaced by their absence; the render's `[*]` holds no dedup key. Done when: those pass; every
   instance reads pending restart (the restart: go-ahead given, user 2026-12-06).
9. **CM9 (`pai-cli`, optional).** `pai model-profile delete --delete-files` under the manager calls the new verb instead of deleting
   as the desktop user. Red: the fake manager receives the roles. Done when: it passes.

**Deploy order and go-aheads.** Go-ahead given (user, 2026-12-06) for CM5's deploy (stop :8580, adopt, rewrite `1ffa699d`) and for
the instance restarts after CM1 and CM8, each done when its slice is ready. CM2, CM3, CM6 deploy on the standing go-ahead. CM4 to CM7 together. CM5's deploy needs the user's
go-ahead (the move, the profile rewrite); CM1 deploys only after the adoption has run (check: no `models--*` folder in
`/mnt/data/llama.cpp`, `1ffa699d` reads `model =`), and takes effect at each instance's restart (go-ahead given). No
llama.cpp package changes. Check at the end: `curl -s 127.0.0.1:8581/models` lists only `Qwen3-Embedding-0.6B-Q8_0`, :8580 only its
own profiles, `POST /models` to either fails, the gateway's `/v1/models` is unchanged.

No drawn view changes: no new component, port or account; the hidden subcommands are children of the manager.

## Live GPU memory on the node page (`PLAN.md` bugs, "the node page's stale GPU memory", user 2026-12-06): designed 2026-12-09, revised the same day; LM1 to LM4 built (LM1 b3d9378c, LM2 f397b031, LM3 d02a2090, LM4 built 2026-12-09), LM5, the page, not built

The bug: on `#/node` the memory meter of ROCm1 always reads 0. The memory section draws the rows of `GET /api/node/devices`,
which the manager's `Devices` / `DevicesAs` answers from `ProbedGpus` (`crates/manager/src/manager/service.rs`): the engine's
`--list-devices` block, free MiB included, cached until the engine exe's modification time changes. The probe runs at the
first read after the manager's start, when the instances have already loaded their models, so the free memory is that
moment's for the manager's whole life, and Read again re-reads the cache.

**Revision (user, 2026-12-09).** The first version tied the live reading to the engine (a llama.cpp patch printing each
device's bus id, the manager matching probe rows to sysfs cards). The user rejected it: memory is the host's, not an engine's,
and a node will run several engines. So the meters now come from the host, read by the manager with no engine involved, keyed
by PCI address; there is no llama.cpp patch and no reading routed through an engine. The engine probe stays as it is, for
placement and the engine's device names.

### What exists (read 2026-12-09, at 0186ea1e)

- The manager already lists the host's GPUs with no engine: `NodeInfo` / `NodeInfoAs` (`service.rs` `node_info`, gate
  `authorize_quietly(.., Action::Control)`, the `As` form for a current `pai` member) answers `pai_core::host::gpu_drivers`
  (every `/sys/bus/pci/devices/*` of the display class, in bus id order, at most `MAX_GPU_ROWS`, under a root a test points at
  a fixture tree) joined by PCI address with the manager's own Vulkan child (`pai-manager vulkan-probe`, cached 600 s) by
  `pai_core::vulkan::join`. Each row (`vulkan::NodeGpu`) carries `pci`, `vendor`, `name` (the Vulkan device's on Linux, the
  device's own on Windows), `driver`, `version` and the Vulkan driver. D-Bus: `(s name, s version, s kernel, s vulkan,
  a(sssssbssstt) gpus, t memory_read_at)` since LM3 (the row's last three fields are the live memory); the bff serves it
  at `GET /api/node` (10 s bound), the page's GPUs section, and since LM4 sends each row's `memory` and `memoryReason`
  and a top-level `memoryReadAt`. Read before LM3, the row was `a(sssssbss)`.
- amdgpu exposes `mem_info_vram_total` and `mem_info_vram_used`, each "the total amount of [currently used] VRAM in bytes", and
  `product_name`, "the product name as returned from the FRU", "only available for certain server cards" (kernel docs, amdgpu
  "GPU Memory Usage Information" and "product_name", https://docs.kernel.org/gpu/amdgpu/driver-misc.html). On this node they
  sit on the PCI device itself, `/sys/bus/pci/devices/<bdf>/mem_info_vram_{total,used}`, mode 0444, for the two R9700
  (`0000:03:00.0`, `0000:07:00.0`, `1002:7551`) and the iGPU (`0000:80:00.0`, `1002:13c0`, total 2 GiB, about 391 MiB used);
  none of the three has `product_name` (read 2026-12-09).
- NVIDIA has no such sysfs file (NVML is its source; `pai-app`'s `hwmon` loads it at run time, which the manager cannot link);
  i915 and xe have none either.
- Windows: `pai-app`'s `hwmon::adapters_free` (`crates/app/src/hwmon/windows.rs` 283-312, type-checked; whether it ever ran on a
  Windows machine is not recorded) reads the PDH counter `\GPU Adapter Memory(*)\Dedicated Usage` with D3DKMT's adapter
  address. DXGI's `QueryVideoMemoryInfo` is no node-wide source: its `CurrentUsage` is "the application's current video
  memory usage" (https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/ns-dxgi1_4-dxgi_query_video_memory_info).
- Consumers of the probe's `freeMib`: the node page's memory section (`fe/src/NodePage.tsx` `MemoryRow`, `MemorySection`)
  and the placement views (`GpuSplit.tsx`, which explains llama.cpp's split by free memory "as of" `probedAt`).

### (1) Where the reading lives

| Option | Cost | Risk |
| --- | --- | --- |
| **H1. The host's GPU rows of `NodeInfo` carry the reading**: each row gains its VRAM total and used (or a reason), the reply a read moment | one wire change to an existing verb; no new gate, route or verb; the rows are already one per card, keyed by PCI address and named | the page's memory section re-reads `/api/node`, which may spawn the Vulkan child once per 600 s (bound 8 s, under the route's 10 s) |
| H2. A new verb `GpuMemory` / `GpuMemoryAs` and route `GET /api/node/gpu-memory` | a verb on both transports, its gate and its mutants, a route, a client call | a second list of the same cards, which the page must join by PCI address |
| H3. Add host rows to `Devices` | one wire change | ties the host's reading to the engine probe's call, whose cold run takes up to 30 s and fails with the engine: the coupling the user rejected |

**Recommended: H1.** It is the smallest change, the host's cards are already listed there with no engine, and a node with
several engines, or none, answers the same. When step 13d's live monitoring lands, its stream supersedes this read; nothing
here blocks it.

### (2) The reading and the answer

- **Read at every `NodeInfo` call**, for each kernel row whose bound driver is `amdgpu`: the two files under
  `sys/bus/pci/devices/<pci>/` of the same root `gpu_drivers` reads, each with a 64-byte cap, bytes floored to MiB. The PCI
  address is the directory name the walk itself found, never an outside input. One read moment per answer, `memory_read_at`
  (Unix seconds).
- **The name** of a row, first that answers: amdgpu's `product_name` (newly read into the kernel row on Linux), the Vulkan
  device's name (the join, as today), else nothing, and the fe shows the vendor and the PCI address it already has. On this
  node the R9700 rows take the Vulkan name. No `pci.ids` lookup (preference: one more file to parse for a fallback rarely seen).
- **Per row**, `memory` is either `{total_mib, used_mib}` (free is `total - used`, the fe's arithmetic, as today's meter) or a
  reason key, each failing closed to "no live value":
  - `memory-no-source`: the card's driver gives no such file (NVIDIA, i915, xe, an unbound device), and always on Windows (4);
  - `memory-read-failed`: an amdgpu card whose file is missing or unreadable, is not a decimal number, or whose used exceeds its
    total.
  A failed read never fails the call: the rest of the answer stands. A Vulkan-only row (no kernel row) has `memory-no-source`.
- **Two identical R9700** are two rows, `0000:03:00.0` and `0000:07:00.0`, with no ambiguity.
- **The iGPU `0000:80:00.0`** is a display-class amdgpu device with both files, so it is a row like any card: its meter is its
  VRAM carve-out (2048 MiB here), not the system RAM (GTT) that ROCm or Vulkan may also use on an APU. The page shows it
  (recommended, question 2); the engine probe's `gpu_pool` still leaves it out of the memory check, unchanged.
- **Wire.** `vulkan::NodeGpu` gains `memory` (`Ok(LiveMemory { total_mib, used_mib })` or a reason key; the coder picks the
  Rust type, the wire is fixed); `NodeInfoReply` gains `memory_read_at: Option<u64>`. D-Bus: the row `(sssssbss)` gains
  `s memory_reason, t total_mib, t used_mib` (`""` reason for a reading, both numbers `0` with a reason), the reply becomes
  `(s name, s version, s kernel, s vulkan, a(sssssbssstt) gpus, t memory_read_at)`, `0` for none. Pipe: row field `memory`
  (`{"total_mib", "used_mib"}` or null) and `memory_reason` (key or null), `memory_read_at` beside the rows; `PROTOCOL` 7 to
  8. A changed D-Bus signature is safe locally: the packages pin every framework package to `-core`'s version, and Windows
  has one framework MSI. `Devices` is untouched.
- **bff** (`crates/bff/src/node.rs`, the `/api/node` document): per GPU row `memory` (`{"totalMib", "usedMib"}` or `null`)
  and `memoryReason` (key or `null`); top level `memoryReadAt` (UTC text as `probedAt`, `null` when none). It adds and judges
  nothing, as today.

### (3) The node page and the engine rows

- **The memory section draws the host rows** of `/api/node`: one per card with a reading, labelled by name and PCI address,
  its meter and "free of total", and the read moment once for the section. Read again re-reads `/api/node`. A host row with a
  reason shows no meter.
- **Engine rows leave the node page's memory section** when any host row has a reading: the engine's view (ROCm0, Vulkan1,
  the probe's free) is a placement fact, and stays on the placement views, which keep reading `GET /api/node/devices` and its
  `freeMib` as of `probedAt`, unchanged.
- **Fallback, the user's answer kept**: when no host row has a reading, the section shows today's engine rows from
  `/api/node/devices`, their meters from the probe's free, labelled with `probedAt`. With host rows this now means: Windows
  (by design, (4)); a node whose cards have no sysfs source (NVIDIA-only, Intel); or, on a Linux node with an amdgpu card, a
  host read failure (each such row says `memory-read-failed`), which is worth a look. A mixed node (amdgpu with NVIDIA) shows
  the amdgpu rows live and the NVIDIA row with its reason, no stale meter, until NVML is designed.
- **Tying an engine row to a host card** (to show "ROCm1 is 0000:07:00.0") is not needed for any of this. If wanted later, it
  is a per-engine option: each engine says, in its own way, which PCI address a device id is (for llama.cpp, the
  `device_id` its backends already know, `ggml-backend.h` 183, which `--list-devices` does not print today). Not designed.
- The designer writes the wording and states.

**Kept**: `Devices` / `DevicesAs`, the engine probe and its cache, the memory check, the placement views. **Moved**: the node
page's memory section from the engine probe to the host rows. **Removed**: nothing on the wire.

### (4) Windows and NVIDIA

**Decided (user, 2026-12-09): no live value on Windows for now.** Every Windows row answers `memory-no-source`, so the page
falls back to the probe's engine rows labelled with their time. When a real Windows node is run, the configurator's PDH and
D3DKMT reading (above) can move into the manager under `cfg(windows)` and fill the same field, keyed by the bus id
`host::display_rows` already builds (domain taken as 0, as there). DXGI is no option (process usage only). NVIDIA on Linux is
deferred the same way: NVML by bus id (`nvmlDeviceGetHandleByPciBusId_v2`, `nvmlDeviceGetMemoryInfo`) when a node with an
NVIDIA card asks for it.

### (5) Security

- **bff to manager**: unchanged. `NodeInfoAs` is answered only to the bff's account for a current member of `pai`, `NodeInfo`
  under the quiet `control` check; the new fields disclose VRAM use, which the same readers already see as the probe's free.
  An attacker holding the bff's account gains nothing new. Polling costs two small reads per amdgpu card and, at most once per
  600 s, the Vulkan child (already the case), so no throttle is added.
- **Manager to sysfs**: the manager reads as root kernel files that are world-readable (0444), so root grants nothing beyond
  the path choice, and the path is the walk's own directory entry under `/sys/bus/pci/devices`, a kernel tree no user can
  write. Reads are capped at 64 bytes. No engine, child or outside text is in the path.
- **Why not the bff reading sysfs itself**: it could on one machine (its unit hides `/dev`, not `/sys`; the files are 0444), but
  in step 14 a node has no bff and the bff may run on another machine, and the node's host facts already come from the
  manager. So the manager reads.
- **Tests** never read the real `/sys`: the reader takes the fixture root, as `host::gpu_drivers` does.

### (6) Slices (each test first; Linux checked, the Windows code type-checked)

1. **LM1 (`pai-core` `host.rs`).** The kernel row reads `product_name` into `name` on Linux, and a new `vram(dev_dir)` reads
   `mem_info_vram_{total,used}` with the 64-byte cap; `gpu_drivers` fills each row's memory (amdgpu: a reading or
   `memory-read-failed`; any other driver or none: `memory-no-source`); `cfg(windows)` always `memory-no-source`. Red (fixture
   tree): two identical amdgpu cards give two rows with their own readings; bytes floor to MiB; `product_name` fills the name
   when present; a missing file, `abc`, or used above total on an amdgpu card is `memory-read-failed`; an `nvidia` row is
   `memory-no-source`; an iGPU-shaped row (2 GiB total) is a row like the others. Done when: they pass, clippy, fmt and the
   Windows type check green.
2. **LM2 (`pai-core` `vulkan.rs`, `client.rs`; `pai-manager` `service.rs`).** `join` carries the memory onto `NodeGpu` (a
   Vulkan-only row `memory-no-source`, the Vulkan name never overriding a `product_name`); `node_info` sets `memory_read_at`.
   Red: the join's cases; `node_info` with a fake `NodeFacts` whose used changes between two calls answers the new value
   each time (the bug's pin, in the host's terms). Done when: they pass and `pai-manager --lib` stays about as fast.
3. **LM3 (wire: `pai-manager` `dbus.rs`, `pipe.rs`; `pai-core` `client/dbus.rs`, the pipe client).** The signature and fields
   of (2), `PROTOCOL` 8. Red: the signature pins in `crates/core/src/client/dbus_tests.rs` (`(sssssbssstt)`, the reply's
   trailing `t`), a pipe round trip of a reading and of each reason, the manager's `tests/dbus_client.rs` reply. Done when:
   they pass on both transports.
4. **LM4 (`pai-bff` `node.rs`).** `memory`, `memoryReason`, `memoryReadAt` in the `/api/node` document. Red: the document of
   a fake answer with one reading and one reason, `null` read moment for none. Done when: they pass; `crates/bff/README.md`
   and `fe/briefs/api-contract.md` updated (docs and designer, as the coordinator assigns).
5. **LM5 (web, `fe/src/NodePage.tsx`, after the designer's brief).** The memory section from the host rows with the read
   moment, Read again re-reading `/api/node`; the fallback to the engine rows labelled with `probedAt` when no host row has a
   reading; a reason row with no meter. UX states: two identical cards and the iGPU live, a mixed node, the fallback. Done
   when: the brief's tests pass and the designer's review is clean.

**Deploy.** Every slice deploys on the standing go-ahead (framework packages only); no llama.cpp package changes and no
instance restarts. Check at the end: the node page shows `0000:03:00.0`, `0000:07:00.0` and `0000:80:00.0`, each meter within
a read of `cat /sys/bus/pci/devices/<bdf>/mem_info_vram_used`, and Read again moves after an instance stop.

No drawn view changes: no new component, port, account or route group.

### Questions for the user (recommendation first)

1. Where the reading travels: (a) on the existing node read (`/api/node`), no new verb; (b) a verb and route of its own.
2. The iGPU at `0000:80:00.0`: (a) shown as its own row, its meter the 2 GiB carve-out; (b) left off the memory section.

## BLs: a start that fails at once is reported as failed (`PLAN.md`, seen live 2026-12-11): designed 2026-12-11, revised the same day after the user's decisions, not built

**What was seen.** Four `start` calls of instance `e3c2f44b` logged `outcome=ok`; each run of
`llama.cpp@e3c2f44b.service` exited about 200 ms after systemd's `Started` line with
`E srv start: couldn't bind HTTP server socket, hostname: ::, port: 8580` (Strata holds `0.0.0.0:8580`), then
`Main process exited, code=exited, status=1/FAILURE` and `Failed with result 'exit-code'` (the node's journal,
read 2026-12-11; `Starting` at 09:53:18.081, `Started` at 18.112, exit at 18.312). A healthy start of `39740683` takes
2.0 s from `Starting` to `Started` (five starts the same day).

### The cause, traced (read at 168fe141, the working tree of BL5s not counted)

1. **The manager only queues the job.** `Manager::start` and `Manager::restart` (`crates/manager/src/manager/service.rs`
   1899-1922, 1935-1958) authorize, take `writing`, run the re-key, id and profile checks, and answer whatever
   `ServiceControl::start`/`restart` answers; `record_action` then writes `outcome=ok` for any `Ok`. On Linux that is
   `SystemdService::unit_job` (`crates/manager/src/manager/dbus.rs` 2410-2417): `StartUnit`/`RestartUnit` with mode
   `replace`, the returned job path dropped (`.map(|_job| ())`), so no job result is ever read. `start`/`restart`
   (2510-2520) are those calls.
2. **Even the job's result would have said "done".** The unit (`xtask/src/linux/system_files.rs` 206-262) is `Type=exec`
   with `ExecStartPost=pai-manager wait-ready %i`, so the start job ends only when `wait-ready` exits (systemd.service(5):
   the post commands' failure fails the unit; a main process that exits during `ExecStartPost=` while that command runs is
   waited for, then the unit stops: systemd v258 `src/core/service.c` `service_sigchld_event`, the `SERVICE_START_POST`
   branch). But `wait_ready` (`crates/manager/src/manager.rs` 512-560) counts the start ready on the first `200` of
   `GET /health` on the host and port read from `$MAINPID`'s argv (`launch_target`, 483), and `--host ::` is polled on
   loopback. Strata, on `0.0.0.0:8580`, answered that `200` 31 ms after `Starting`, before llama-server had tried to bind:
   the job ended `done`, systemd logged `Started`, and the engine died 200 ms later. The comment at `LaunchTarget::NotEngine`
   already names the trap ("any listener answering 200 there ... is not this instance being ready") but guards it only
   while the main process is not yet the engine.
3. **No reason travels.** A `ServiceError` carries systemd's own text, and the bff turns it into 502
   `client-service-failed` with no detail (`crates/bff/src/manager_errors.rs` 19-22); the instance's state is a bare
   `UnitState` (`service.rs` 176-184) with no cause, and the journal of the unit is readable only by root and the groups
   `systemd-journal`, `adm`, `wheel`.
4. **The page.** The bff answers 204 once the job is queued (`crates/bff/src/control.rs` 155-196); the page settles on one
   fresh read (`fe/src/run.ts` 3-5), which here came while the unit read `active` or `activating`. It has a `failed`
   text (`run-ended-failed`, `fe/src/run.ts` 61) but no reason to put beside it.
5. **Windows.** `ScmService::start` (`crates/manager/src/manager/windows/scm.rs` 132-152) answers once `StartServiceW`
   returns, which is when the service's `ServiceMain` thread exists, the state still `SERVICE_START_PENDING`
   ("StartService does not wait for the first status update", https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-startservicew,
   Remarks). `instance_main` (`windows/entry.rs` 201-250) reports `SERVICE_RUNNING` as soon as llama-server is spawned and
   `SERVICE_STOPPED` with the child's code as a service-specific exit code when it exits (`exit_report`,
   `crates/manager/src/manager/windows.rs` 434-441, read back as `Failed` by `unit_state`, 416-429). So Windows answers ok
   for the same failure, and has no readiness check at all.

### Decisions (user, 2026-12-11)

1. **No call blocks on the job** (the user's words: "there is an intermediate state, starting; in any case the interface
   and the managers should have all asynchronous calls and should never block waiting for something"). Start and Restart
   answer as soon as the job is queued, with the instance in `starting`; the state read then reads `running` or
   `failed` with the reason, and the page follows it with the polls it already runs. This replaces the bounded wait of the
   first draft (2026-12-11), which is withdrawn.
2. **Whoever may start the instance sees the engine's error line** (option (a) of the first draft).
3. **No port check before the start for now** (option (a)): the engine's line says "port in use".

### Options

**(1) How the manager learns the outcome without blocking a call.**

| Option | What it does | Costs and risks |
| --- | --- | --- |
| **(a) Honest readiness, and the unit's own state is the record** | `wait-ready` counts a `200` only when the listening socket on the launch's port belongs to `$MAINPID` (BLs1); the state read answers what systemd holds: `activating` while the start job is queued or running, `active` only after owned readiness, `failed` otherwise | No thread, no subscription, no record of ours that can drift from systemd's; the state survives a manager restart; one extra property read (`Job`) per state read |
| (b) A follower in the manager | (a)'s readiness plus one long-lived `JobRemoved` subscription; the manager keeps an in-memory `starting/running/failed` map per instance, written when the job ends | A second copy of a state systemd already keeps: lost at a manager restart, wrong if a job is cancelled by another client (`systemctl`), one more thread to stop cleanly; its only gain is a line in the log of who acted when the start ends |
| (c) Settle check | queue, sleep about 2 s in the background, read `ActiveState` | A heuristic: an engine that dies at 2.1 s passes; leaves cause 2 for every unit ordered after an instance |

**Recommended: (a).** With BLs1, systemd's `ActiveState` already moves `activating` then `active` or `failed` at exactly the
moments the user asked for ("starting, then running or failed"), and reading it never waits. The `JobRemoved` follower (b)
is only worth adding if the user wants the end of each start written in the log of who acted (question 1 below); systemd
already writes it in the unit's journal (`Started ...` or `Failed with result ...`).

**(2) Where the reason comes from.** As decided: the unit's result and code, keyed, plus the engine's first error line of
that run, as data. The line is reliable to find: llama.cpp v1.1.1 turns the log prefix and timestamps on by default
(`common/common.cpp` 412-413 `common_init`), so every engine line reads `<M.ss.mmm.uuu> <L> <text>` with `L` one of `I`,
`W`, `E` (`common/log.cpp` 125-140); the journal shows exactly that (`0.00.180.666 E srv start: couldn't bind HTTP server
socket, hostname: ::, port: 8580`). The FIRST `E` line of the run is the cause, the later ones its consequences
(`exiting due to HTTP server error`). The run is the journal match `_SYSTEMD_INVOCATION_ID=<the unit's InvocationID>`
(systemd.journal-fields(7), https://www.freedesktop.org/software/systemd/man/latest/systemd.journal-fields.html; checked
on this node: the engine's stdout lines of `e3c2f44b` carry it). No launch flag changes. The other choice, the keyed
result and code only with the `journalctl` command to run, leaves the user opening a terminal to learn "port in use".

### Design

1. **Readiness that belongs to the instance (Linux `wait-ready`).** A round counts ready only when the `200` came AND a
   listening TCP socket on the launch's port is one of `$MAINPID`'s descriptors: the inodes of the `LISTEN` rows (state
   `0A`) for that port in `/proc/net/tcp` and `/proc/net/tcp6`, matched against the `socket:[<inode>]` links of
   `/proc/<MAINPID>/fd` (proc(5), https://man7.org/linux/man-pages/man5/proc.5.html; `wait-ready` runs as the unit's
   `User=`, the engine's own account, so it may read that process's `fd`). A foreign listener's `200` is a round not ready,
   retried; the engine's exit makes the next round's argv read fail, so `wait-ready` exits 1 (`ReadyFailure::NoPort`)
   and the unit fails, within one 2 s interval. The `/proc` reads become arguments of `wait_ready`, as the cmdline read is,
   so a test drives them with no socket. While `wait-ready` runs, the unit is `activating` (ActiveState "Changing from
   inactive to active", org.freedesktop.systemd1(5),
   https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html), and it becomes `active` only
   when `wait-ready` exits 0.
2. **Start and Restart answer at once (Linux).** `Manager::start`/`restart` keep their gates and checks, call
   `ResetFailedUnit` (as the gateway's switch does, NS7a: the previous run's `failed` is cleared, so the read right after
   the call does not show the old failure, and five failures in 10 s do not refuse the next click with
   `start-limit-hit`), queue the job as today under `writing`, and answer. Nothing waits on the job: the answer means
   "queued", which is what `outcome=ok` in the log of who acted then says. What the call can know at once still refuses
   at once, as today (authorization, the re-key, no model profiles, systemd refusing to queue).
3. **`starting` on the state read.** `SystemdService::status` reads, beside `ActiveState`, the unit's `Job` property ("the
   job currently scheduled or executed for this unit, if there is any. If no job is scheduled or executed, the job id
   field will be 0", org.freedesktop.systemd1(5)): a unit with a queued `start` or `restart` job reads `Activating` even
   while its `ActiveState` is still `inactive` or `failed`, so the read straight after the call answers `starting`, never
   the state before it. During a restart's stop (the snapshot save) the unit reads `deactivating`, which is true. The wire
   name stays `activating` (the page's `instance-state-activating`, "Starting").
4. **The reason of a failed run.** `UnitFailure { result, code, line }`: `Result` ("the execution result of the last run of
   the service", values such as `exit-code`, `signal`, `timeout`, `start-limit-hit`, `oom-kill`) and `ExecMainStatus` of
   the `org.freedesktop.systemd1.Service` interface, and `line`, the first `E` line of the run (a `journalctl
   _SYSTEMD_INVOCATION_ID=<hex> -o cat --no-pager` child, at most 2 s and 64 KiB read, `None` when it finds none; the line
   stripped of its timestamp and level, control characters removed, cut at 300 characters). A new read
   `InstanceFailure(id)` / `InstanceFailureAs(id, principal)` answers, for an instance whose state is `failed`, the keyed
   `{key: "instance-start-failed", args: [display name, reason]}`, else none. The reason is the line when there is one,
   else the keyed result: `instance-failed-exit-code` `[code]`, `instance-failed-signal` `[signal]`,
   `instance-failed-timeout`, `instance-failed-other` `[result]` (in `cli.toml`, `checks.rs`'s list, `Refusal::text` and
   `en_US.json`). It needs `control`, the right that starts the instance (decision 2; the unauthenticated `Status` hands out
   no journal line). The manager caches the answer per `(id, InvocationID)`, so a polled page costs one journal read per
   failed run; the journal child runs in the call's own blocking task, bounded at 2 s, so it delays only that read.
   PROTOCOL 11. A failure any time later (a crash an hour after the start) reads the same way.
5. **The bff and the page.** `GET /api/instances` rows gain `failure: {key, args} | null`, asked only for rows whose state
   is `failed`; `POST .../start|restart` keep answering 204 at once. The page keeps its polls: after a run it reads
   `Starting`, then `Running`, or `Failed` with the reason under it (the instance page, the Overview tile, the run alert's
   settled text `run-ended-failed` gaining the reason). The settle rule must treat `activating` as not settled (the
   designer's brief and the tester check it; `fe/src/run.ts` `settledText`). `pai server start` answers at once and says
   the instance is starting; `pai server status` shows `failed` with the reason.
6. **What replaces the 10 s cap: the bounds that already end `starting`.** On Linux `starting` cannot last forever:
   `wait-ready` gives up at `WAIT_READY_DEADLINE` (600 s, `crates/manager/src/manager.rs` 303) and exits 1, and the unit's
   `TimeoutStartSec=11min` is the backstop (`system_files.rs` 246); either ends in `failed` with `Result` `exit-code` or
   `timeout`, which (4) reports. No new bound is needed. A router start takes 2.0 s on this node, so `starting` normally
   lasts one poll.
7. **Windows (type-checked; Windows CI where named).** `StartServiceW` already returns at `SERVICE_START_PENDING` ("StartService
   does not wait for the first status update", https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-startservicew,
   Remarks), and the restart already starts from a thread: no manager call changes. `instance_main` reports
   `SERVICE_START_PENDING`, raising its checkpoint every 2 s within a 10 s wait hint, until the router answers `200` with its
   listening port owned by the child (`GetExtendedTcpTable` with `TCP_TABLE_OWNER_PID_LISTENER`, AF_INET and AF_INET6,
   https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedtcptable), then `SERVICE_RUNNING`;
   a child that exits first ends in `SERVICE_STOPPED` with its code as today (read as `Failed` by `unit_state`,
   `windows.rs` 416-429); a router not ready at the same 600 s deadline is killed and stopped with a failure code. That is
   Windows' bound on `starting`, and BL3d's `StartPending` report: one slice. `InstanceFailure` there reads the
   service-specific code and the first `E` line of `%ProgramData%\llama.cpp\logs\llama-server@<id>.log` (this run's file:
   `instance_main` keeps the previous run as `.previous.log`). Between a restart's stop and its delayed start the service
   reads `stopped` for a moment; `ScmService::status` answers `Activating` while the restart gate (`RestartGate`) holds a
   current pending start for the id (new: today it answers the SCM's state alone). Unverified: whether the SCM delivers `SERVICE_CONTROL_STOP` to a service in `SERVICE_START_PENDING` that
   lists `SERVICE_ACCEPT_STOP` (the SERVICE_STATUS page does not say,
   https://learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_status); the CI run checks a Stop during
   the pending window.

### Trust boundaries and what fails closed

- `start`/`restart` cross the same boundary as today (D-Bus or the pipe, `control`, or the `As` pair); nothing new is
  written. The new data leaving the manager is one engine line of a failed run, from a journal the caller may not read;
  `InstanceFailure` gives it only to a caller who may `control` the instance, or to the bff for a current `pai` member
  (decision 2). On Windows that log is already readable by Users (`%ProgramData%\llama.cpp\logs\`). An attacker who can
  start an instance learns the engine's first error of a run: a path, an address, a device name.
- The line is engine output: control characters stripped and length capped before it enters the answer, so it cannot forge
  a second line in the bff's stderr or the page.
- Fails closed: a foreign listener never makes an instance `running` (BLs1); a journal read that fails or finds no `E`
  line still answers the keyed result and code; a `Job` read that fails answers `ActiveState` alone (today's answer).

### Keeps, moves, removes

Keeps the verbs, their gates, the run routes and their 204, and the asynchronous answer. Moves the "is it running"
judgment from the first `200` on a port to the instance's own socket, and adds the reason to the state read. Removes
nothing. The unit file does not change (no llama.cpp package needed); `wait-ready` is the framework's.

### Slices (each test first; Linux checked, Windows type-checked; after BL5s, which edits `service.rs`)

1. **BLs1 (`pai-manager` `manager.rs`): honest readiness.** Red: `wait_ready` with a health stub answering `200` and a
   socket read naming no inode of `$MAINPID` keeps polling to the deadline; with the inode it answers ready; with the
   cmdline read failing after a `200` it answers `NoPort`. Done when: they pass, `pai-manager --lib` time unchanged, and on
   the deploy a start of `e3c2f44b` while Strata holds :8580 shows no `Started` line in the journal and the unit reads
   `failed`.
2. **BLs2 (`pai-manager` `service.rs`, `dbus.rs`): `starting` at once.** `ResetFailedUnit` before the job; `status` reads
   the unit's `Job` and answers `Activating` for a queued start or restart job. Red: a fake `ServiceControl` records the
   reset before the start; the status mapping (a queued job over `inactive` and over `failed` is `Activating`, no job keeps
   `ActiveState`) as a pure function; the systemd stand-in answers `Job` for the bus test. Done when: they pass; on the
   deploy `pai server start --instance e3c2f44b` answers at once and `pai server status` reads `failed` within 3 s.
3. **BLs3 (`pai-core`, `pai-manager`): the reason.** The pure `first_error_line(text)` (timestamp and level form, control
   characters, the 300 cap) in `pai-core`; `UnitFailure` from `Result`, `ExecMainStatus` and the journal child behind a
   seam; the keys. Red: the parse on the journal text of 2026-12-11 (bind line first, `exiting due to` ignored), a run with
   no `E` line, a line with an escape sequence; the key chosen for each `Result`. Done when: they pass.
4. **BLs4 (`pai-manager` both transports, `pai-core` client, `pai-bff`, `pai`): the failure on the state read.**
   `InstanceFailure(As)`, PROTOCOL 11, the cache per invocation, the rows' `failure`, `pai server status`'s reason line.
   Red: a pipe and a D-Bus round trip; the refusal of a caller without `control`; one journal read for two polls of the same
   run; the bff row `failure` `null` for a running instance and filled for a failed one. Done when: they pass and the
   deploy's `GET /api/instances` shows the bind line for `e3c2f44b`.
5. **BLs5 (web, after the designer's brief).** `Starting` not settled, then `Failed` with the row's reason on the instance
   page, the Overview tile and the run alert. Done when: the brief's tests pass and the designer's review is clean.
6. **BLs6 (Windows, type-checked, Windows CI; joined with BL3d): `START_PENDING` until owned readiness, the 600 s deadline,
   the gate's `Activating`, the log-file reason.** Red: the pure decision functions (pending, running, stopped with code,
   deadline) in `windows.rs`. Done when: type check green and a CI step starts an instance whose port a test listener holds
   and reads `failed` with the reason.

No drawn view changes: no new component, port, account or route group.

### Still open (recommendation first)

1. The end of each start in the log of who acted: (a) no, systemd's journal of the unit records it (`Started` or `Failed
   with result`), and the log of who acted keeps recording what was asked; (b) yes, which needs the `JobRemoved` follower of
   option (1b), a background thread whose record is lost at a manager restart.

## DV: a server profile's `Devices` overrides each model's `device` unseen (`PLAN.md`, seen live 2026-12-11): designed 2026-12-11, option (a) and both decisions taken by the user 2026-12-11; DV1 built 2026-12-11 (the render bound and the launch), the save refusal is DV1b

**What was seen.** The embedder's entry pins `device = ROCm1` with `split-mode = none`; its server profile
`server@180f7be5.ini` sets `Devices = ROCm0,ROCm1`. The router runs with `--device ROCm0,ROCm1`, and llama-server loaded the
embedder on ROCm0.

### The cause, traced

1. **The launch puts `Devices` on the router's argv.** `launch::server_args` (`crates/core/src/launch.rs` 95-107) pushes
   `--device <Devices>`; its comment says why: "the router overlays its own argv on every model profile
   (`preset.merge(base_preset)`), so this wins over each profile's `device`". `ServerConfig.devices`
   (`crates/core/src/server_cfg.rs` 62-66) and the comment written into every `server@<id>.ini` (856-863, "wins over a
   profile's own device") say the same. `instance_command` (296-) and the macOS direct launch (`crates/app/src/runstate.rs`
   490) both use `server_args`.
2. **llama.cpp's router overwrites the model's `device`.** In v1.1.1 (`build-linux/llama.cpp`, read 2026-12-11)
   `load_models` cascades `[*]` into each preset, then "overlay router's own CLI args on top of every model preset" with
   `preset.merge(base_preset)` (`tools/server/server-models.cpp` 785-788), and `common_preset::merge` overwrites every
   option the router has (`common/preset.cpp` 136-140). `unset_reserved_args` (`server-models.cpp` 285-302) drops models
   dir, max, margin, preset, keys, TLS, connect and MCP, not `device`. So every child gets the router's device list.
3. **Ours knew, and then the entry page gained a GPU picker.** "Resources belong to the server profile" (this file,
   fact 1 and the `Devices` row of its table (2)) decided `Devices` wins, and the device bound `devices_outside`
   (`crates/core/src/checks.rs` 982-1010) skips `device` on purpose (`DEVICE_LIST_KEYS[1..]`, 990). Since IP3b, `device` is a
   `PLACEMENT_KEYS` entry key (`checks.rs` 514-517) that the instance profile's per-model page edits
   (`fe/src/InstanceProfileModelEntry.tsx` 903-939), and the render copies it into `models@<id>.ini`
   (`crates/core/src/assign.rs` `render_profile`, 250-300): a value the page saves and the engine never uses whenever the
   server profile sets `Devices`. With `split-mode = none` and the list `ROCm0,ROCm1`, the main GPU is the first, ROCm0.
4. **The router does not need `--device` for anything else.** Its memory accounting reads the devices each child reports
   (`tools/server/server-models-sched.cpp` 540-595), not its own list.

### Options

| Option | What changes | Costs and risks |
| --- | --- | --- |
| **(a) `Devices` becomes each model's default and bound, set in the render, not on the router's argv** | The manager's launch stops passing `--device`; `render_profile` writes one `device` line per rendered section: the model's own pin when it lies inside `Devices`, else `Devices`; `devices_outside` judges `device` too | The pin works as the page promises; the bound holds (no rendered section names a GPU outside `Devices`). Loses the router-start check of fact 2: a vanished GPU fails each model's load instead of the instance's start. Changes the launch argv, so the change takes effect at each instance's restart |
| (b) Refuse a pin while `Devices` is set | The entry save refuses `device` unless the server profile leaves `Devices` unset (new key); the page hides the picker then | Honest and small, but the user's case (embedder on ROCm1, the chat model on both, one instance) is impossible except by unsetting `Devices` and losing the bound |
| (c) Say it on the page only | The entry page notes "the server profile's GPUs win" when `Devices` is set | Nothing breaks, nothing works: the picker stays a dead control |
| (d) Patch llama.cpp so the router does not overlay a preset's own `device` | One line in `server-models.cpp` | A patch kept against every release for behaviour upstream wants ("so that e.g. `llama-server --temp 0` is honoured by all child processes", 785) |

**Recommended: (a).** It is the meaning the entry page already shows, with the bound kept by the manager rather than by
the router's overwrite.

### Design (a)

1. **The render.** As built in DV1: the manager's `render_instance(id, pool, profiles, profile, devices)`
   (`crates/manager/src/manager/service.rs`) passes `pai_core::assign::render_profile`'s text to `with_devices`, with the
   `Devices` of the instance's server profile (the one `paths::instance_server_profile` resolves, as every reader does;
   `render_of_id` reads it). With `devices` unset or blank the render is unchanged, byte for byte. With a value, each
   rendered section is written with exactly one `device` line (`ini::text::set_key`: in place of the first, any case,
   the others collapsed, or appended): the effective pin (the section's own `device`, which the entry's lands in, else
   the pool `[*]`'s) when every name of it lies inside `Devices` (case-insensitive), else `Devices` itself. DV1 renders a
   `none` pin as `Devices`; DV1b moves the render onto the save's rule, where `none` is inside (3). Every other `device` line of the section
   is dropped. So a model with no pin gets the server profile's GPUs (today's effect), a pin inside the set works, and a pin
   outside it, saved before this change, keeps today's effect: it cannot escape the bound.
2. **The launch.** `instance_command` builds the router's argv without `--device`; the macOS direct launch (`pai` with
   `server.ini`, no render) keeps it, since nothing else carries the GPU set there. The comment in `server_cfg.rs`'s
   template (856-863) and in `launch.rs` (95-103) say the new meaning: "the GPUs every model of the instance may use, and
   the GPUs of a model that names none".
3. **The check (amended 2026-12-11 after DV1's review).** The render already bounds `device` (1), so the only check
   left for it is one that tells the saver: **the entry save refuses a NEW `device` value outside the `Devices` of the
   instance profile's server profile**, nothing else does. Why this and only this:
   - The render cannot refuse: `check_pair_devices` (`service.rs`) judges the render after the bound, where every
     `device` is already inside `Devices` or equal to it, and its `outside_devices` still reads `DEVICE_LIST_KEYS[1..]`.
     Both stay as they are: they keep judging `device-draft`, `mmproj-device` and `override-tensor`, which the render
     does not bound (R3).
   - An entry has ONE server profile to judge against: an instance profile names one `ServerProfile` (its pool section;
     `paths::instance_server_profile` resolves every instance of the profile to it), so "the instances running it may
     use different server profiles" does not arise in the new record shape. The save reads that file (`profile_rows`'s
     `server_profile`, then `paths::instance_ini`) and its `[Server] Devices` as `server_cfg::from_text` reads it.
   - Only a changed value is judged: the sent `device` (trimmed) against the entry section's own `device` as the reader
     sees it (the value cut at `;`/`#`). An equal value passes, so a pin saved outside before DV1 (decision 2), or left
     outside by a later narrowing, is never re-refused when the page saves another key of the entry. A sent entry with no
     `device` judges nothing. `Devices` unset, or a server profile file that is missing or unreadable, bounds nothing
     (the render leaves `device` as llama.cpp reads it).
   - The predicate is the render's: one rule, `checks::devices_outside` on the line `device = <value>`, used by the save
     and by `with_devices` (which today has its own `pin_inside`). That rule takes `none` as inside any set (a CPU-only
     model uses no GPU, so it escapes no bound) and leaves an empty entry to `device_list`'s own refusal; DV1's
     `pin_inside` instead renders a `none` pin as `Devices`, so DV1b moves the render onto the shared rule.
   - Not judged at a server profile save that narrows `Devices`, nor at an instance profile switch to another server
     profile: both are legitimate changes of the set, and refusing them would block the server profile's owner on a
     pin set elsewhere. The pin then renders as `Devices` and the page flags it (4), the state decision 2 already accepts
     for an old pin. No baseline across files is needed.
   - The refusal is the existing key `model-profile-device-outside`, values `[model label, holder, "device", value]`,
     with the holder the instance profile's name (else its id) at the entry save and the instance at the render check, as
     today. Its two texts (`cli.toml`, `en_US.json`) drop the word "instance" before `{1}` so they read for both holders.
     Nothing is written on a refusal: the check runs before `write_entry_section`, beside `check_entry_values`.

   The page offers only the server profile's GPUs (it already limits its picker, `limitedProbe` in
   `fe/src/InstanceProfileModelEntry.tsx`), so the refusal reaches a direct API caller or a page whose server profile
   narrowed under it, not the ordinary user; refusing nothing was weighed and rejected (see the decision below): the
   bug DV fixes is a saved value the engine silently does not use, and an accepted outside pin is that bug again.
4. **The page (designer's brief).** The entry page's GPU picker offers the server profile's GPUs (it already titles them,
   `instance-profile-entry-devices-of`); no pick reads "all GPUs of the server profile (ROCm0, ROCm1)"; a saved pin outside
   the set is shown with a note that the server profile's GPUs are used instead.

**Effects on a running node.** The manager re-renders every instance at its start, so the deploy rewrites
`models@<id>.ini`; until an instance restarts its router still carries `--device` on its argv, which still wins, so a
running model changes nothing. After the restart a pinned model loads on its pin (the embedder on ROCm1); a model with no
pin loads as before. Whether the instance rows read "pending restart" after the deploy depends on the convergence rule's
inputs (the launch render or the argv): the coder states which in the slice report. Strata and macOS are untouched.

**Trust boundaries.** None move: the server profile and the entry are written by `configure` as today, and the render is
the manager's. The bound is now enforced at render time by the manager instead of by llama.cpp's overwrite: a hand-edited
pool or entry naming a GPU outside `Devices` still renders `Devices` (fails closed). A device the node lost fails the
model's load (the router's `/models` shows it failed, the journal says `invalid device`) instead of the instance's start.

### Slices (each test first; after BL5s)

1. **DV1 (`pai-core` `launch.rs`, `checks.rs`, `server_cfg.rs`; `pai-manager` `render_instance`, `with_devices`):
   one slice, since the render must gain the bound in the same change that drops `--device`.** Red: the render with
   `Devices` unset is byte-identical to today's; with `ROCm0,ROCm1` a section with no pin gains `device = ROCm0,ROCm1`, a
   pin `ROCm1` stays `ROCm1` once, a pin `ROCm2` becomes `ROCm0,ROCm1`, a `[*]` pin counts as the section's;
   `instance_command`'s argv has no `--device` while `server_args` for the direct launch keeps it; a manager render test
   names a server profile different from the instance id. The entry save's refusal and the `none` pin moved to DV1b
   (2026-12-11): the render is safe without them (an outside pin lands on `Devices`, a `none` pin on `Devices` too), so
   DV1 can be committed as built. Done when: they pass, and after the deploy and a restart of the embedder's instance (the
   user's go-ahead: it restarts llama-server) the embedder loads on ROCm1.
2. **DV1b (`pai-manager` `set_instance_profile_model`, `with_devices`; `cli.toml`, `en_US.json`): the save refusal of
   (3), and the render on the shared rule.** Red, in `crates/manager/src/manager/service_tests.rs`, every fixture with
   instance profile `gpu` naming server profile `srv1` whose `Devices = ROCm0,ROCm1`, run by an instance `a1b2c3d4` (an id
   different from both):
   - `dv1b_entry_save_refuses_a_new_device_outside_devices`: an entry with no `device` saved with `device = ROCm2` is
     `Invalid` `model-profile-device-outside` with values `[<model label>, "gpu", "device", "ROCm2"]`, and the pool's
     bytes are unchanged;
   - `dv1b_entry_save_keeps_an_old_device_outside`: an entry holding `device = ROCm2` saved with `device = ROCm2` and a
     changed `n-gpu-layers` lands, both values written;
   - `dv1b_entry_save_refuses_a_changed_device_outside`: an entry holding `device = ROCm2` saved with `device = ROCm3`
     is refused as above, naming `ROCm3`;
   - `dv1b_render_keeps_a_none_pin`: with `Devices = ROCm0,ROCm1` a section pinned `device = none` renders `device =
     none` once.
   Guards that stay green: an entry saved with `device = ROCm1` lands; with `srv1` leaving `Devices` unset, `device =
   ROCm2` lands; `dv1_render_*` unchanged. Done when: those pass and the strings lint passes with the reworded texts.
3. **DV2 (web, after the designer's brief):** the picker's empty-state text, the outside-pin note, and the refusal of
   DV1b shown on the GPUs field.2. **DV2 (web, after the designer's brief):** the picker's empty-state text and the outside-pin note. Done when: the
   brief's tests pass and the designer's review is clean.
4. **DV3 (docs):** "Resources belong to the server profile" fact 1 reworded where it describes the effect, the server
   profile page's help, `crates/README.md`.

No drawn view changes.

### Decisions (user, 2026-12-11)

1. The meaning of `Devices`: (a), the GPUs every model of the instance may use and those of a model that names none (the
   allowed set and the default); a pin inside the set works. Not (b), a pin refused while `Devices` is set.
2. A pin saved outside the set before this change: (a), rendered as the server profile's GPUs (today's effect) and flagged
   on the page. Not (b), refused at the manager's start.

### Decision (architect, 2026-12-11, after DV1's review; within the user's two decisions)

3. Where `device` is refused: only at the entry save, only a changed value, against the one server profile of the
   entry's instance profile (3). Weighed: (i) that rule, about 20 lines and three tests, the saver told at once; (ii)
   refuse nothing and rely on the render and DV2's flag, no code, but the API then accepts a value the engine does not
   use, the very defect DV closes; (iii) also refuse at a narrowing server save and at a switch, which needs a baseline
   across the pool, the record and every server file, and blocks a legitimate change of the set on a pin made elsewhere.
   (i) taken. A `none` pin counts as inside any set (CPU only escapes no bound): the user may overrule it, in which case
   DV1b's `dv1b_render_keeps_a_none_pin` flips to a refusal of `none` and the render keeps `pin_inside`.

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
   manager and the API grows a node prefix; the local mode stays as it is.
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

**Promote.** `pai node promote [--name <node>]` (and the same in the GUI later), a `configure` call to the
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
**accepted** by the user on 2026-11-22, the defaults taken; no migration (pre-release: the packages are installed fresh).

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
- Port: a proposal, 23603 ("Default TCP ports"), set in the node's config, opened in the firewall by the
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
  instance and preset route under `/api/nodes/{node}/...`, same bodies and errors, plus the keys
  `director-unavailable` and `node-unavailable`. Local mode keeps today's routes; the web UI picks
  its base path from `nodes`. Everything is per node (instances, presets, models), so the node is only a
  prefix.
- The web UI: a Nodes list on the Overview and node-scoped pages; the designer's brief first, as for
  every slice users see.
- Practical prerequisite: a hub is usually reached from another machine, so the bff's LAN access (TLS
  for browsers, `Secure` and `__Host-` on the cookie: `PLAN.md` step 10 slice 6b leftovers) comes before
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
  | **A. The node pulls: HTTPS `GET /store/<name>` on a director listener, TLS 1.3 mutual, certificates from the director's CA (the listener that also takes renewals)** | A listener in the director (unprivileged, its own port, a proposal: 23602); HTTP range requests give resume for free (RFC 9110, "Range Requests") | The director must be reachable from the nodes, the reverse of the answer to question 1 | **Recommended**: it is what the user asked ("an endpoint to download"), and a big transfer is a plain stream, not 1 MiB JSON frames |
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
  fetch from Hugging Face on the node, and the GUI's download still works. The store is a second source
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

0. **Before step 10 slice 6b part 3 hardens** (no new behaviour): the acting principal is a field of
   the request beside the transport caller, not folded into `Caller` (below). Done when: a test pins
   that a call from the bff carrying a principal reaches the Authority as (caller, principal, action).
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
for live logs, the director on Windows, promote and demote in the GUI, a CLI for the node list beyond
promote and demote, the gateway across nodes
(R11's routing across instances on several machines).

### What the current code should change before it hardens

- **The manager's caller model** (built: Part 1, "Acting for a signed-in user"). `Caller(String)` stays
  the transport identity and the user the bff vouches for is `Requester.principal`, carried by the
  `<Method>As` methods; the peer of slice 2 is one more kind of caller, not a third way to name a user.
- **The bff's identity.** `session::Identity { user }` (`can_configure` went with the 2026-11-15
  decision); let the user be a principal with its origin (the machine that checked the
  password), so a node's log can tell `alice@hub` from a local `alice`.
- **The bff's upstream.** Today one `ManagerClient` per request with one 5 s `MANAGER_TIMEOUT`. Put
  the upstream behind a seam that returns a client for a node (one node, "local", in local mode), and
  budget timeouts per hop (node < director < bff < the web UI's), which slice 9 of step 10
  already needs for long stops.
- **The revision** (`PLAN.md` step 10 slice 8): key the hash before it crosses a network, as already
  planned.
- **A protocol version** (built: Part 1, "Acting for a signed-in user"): `Version` answers the
  framework version and the protocol (5 today, `manager::pipe::PROTOCOL`) to anybody; nothing calls it in production yet.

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
