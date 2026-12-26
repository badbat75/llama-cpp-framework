# Brief 139: texts true on Windows too

Criteria are **TW139.n**; test names cite them so. Strings only: no component, style, route or bff change.
It amends the texts of briefs 55, 58, 59, 68 and 70; everything else there stays (where each text shows,
its role, the focus).

## 1. Decisions

| Point | Decision, and why |
| --- | --- |
| **One wording per text** | Every text below can be true on both systems, so none depends on the OS and no page needs to know it. (Where one must, the row says it: the models folder's `windows`, brief 125) |
| **The log in the web UI, not a command** | The gateway page already has **Show log** beside the switch. It reads the journal on Linux and the log file on Windows, and needs no shell on the server |
| **Two logs, by what failed** | A gateway that started and then failed wrote why in its own log. When the service manager refuses the job (502 `client-service-failed`) the gateway may never have run: the reason is the manager's message, which the bff writes to the **web service's** log (`crates/bff/src/manager_errors.rs` `service_failed`, called in `node.rs` for the setting write and the switch). Today's two texts for that case point to the wrong log, on Linux too |
| **Names as the user sees them** | "Show log", "Settings > System" and "Show web service log" are the words of `instance-show-log`, `nav-settings`, `nav-settings-system` and `settings-logs-web` |
| **No link inside the alert** | Show log is on the same page, before the alert in reading order. A link in each text would need new markup for a rare failure |

## 2. Strings

- **TW139.1** `fe/src/strings/en_US.json` holds exactly:

| Key | English |
| --- | --- |
| `settings-gateway-restart-failed` | `Saved, but restarting the gateway failed. The web service's log says why: Settings > System, Show web service log.` |
| `settings-gateway-service-failed` | `The service manager refused to change the gateway. The web service's log says why: Settings > System, Show web service log.` |
| `settings-gateway-failed` | `The gateway did not start. Its log says why: use Show log on this page. Fix the cause, then switch it off and on again.` |
| `settings-gateway-failed-note` | `The gateway has failed and is not running. Its log says why: use Show log on this page. Fix the cause, then switch it off and on again.` |
| `boot-hint` | `Starts llama-server when the system starts, before anyone logs in: the instance's service is enabled.` |
| `node-usage-unavailable` | `Live figures and their history are not available: the observer service did not answer.` |

`boot-hint` now has the form of `boot-hint-strata`; its `systemctl` line also named `default`, an instance
that no longer has that id. `node-usage-unavailable` said that Windows has no observer: the framework's
MSI installs one (`installer/AGENTS.md`, "The observer").

- **TW139.2** No value in `en_US.json` contains `journalctl`, `systemctl`, `sudo`, `/etc/` or `journal`
  (any case). `/var/` is in `server-snapshot-folder-hint` alone, which gives both systems' paths.

## 3. Accessibility

Nothing changes: the alerts keep `role="alert"` and the failed note its place
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The texts name controls by their labels, never by
position or colour ([1.3.3](https://www.w3.org/TR/WCAG22/#sensory-characteristics)).

## 4. Tests

- TW139.1: the six values, exact, in `fe/src/strings.test.ts`; the same six in the copy in
  `fe/src/test/bff.ts`. TW139.2: one test over all the values.
- The tests that show these texts read them by key and stay as they are. So does `fe/ux/check.js`: it reads
  the strings file, and the 30 characters it takes of the two `failed` texts do not change.
- UX check: `UX_STATES='settings-gateway-failed*,settings-gateway-turn-on-failed,node-usage-unavailable'`.

## 5. Checked and left as they are

| Texts | Why |
| --- | --- |
| `server-snapshot-folder-hint`, `server-hipblaslt-hint`, `server-cpu-threads-hint`, `server-allreduce-hint`, `model-profile-load-mode-default`, `model-profile-load-mode-hint` | They say what differs per system and name it |
| `settings-models-dir-*`, `api-node-models-dir-*` | Windows has its own texts already (brief 125) |
| `api-client-service-failed`, `run-ended-failed` | "log", no command. Whether the first names the right log is the same question as in section 1, for instances: not this slice |
| `download-error-account` ("is root") | Downloads do not run on Windows yet (`crates/bff/README.md`, "Downloads") |
| `settings-web-moved-*` commands | `pai` is on both systems |

## 6. Out

A link in the alerts; what the logs hold; the texts of `cli.toml`.

Sources: the files named above, as of 2026-12-26; WCAG 2.2, https://www.w3.org/TR/WCAG22/. Not seen
rendered: only words change, each text but two is shorter than today's.
