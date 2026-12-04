# Brief 35: the engines' port refusals in the web UI (slice 13e-P7)

`PLAN.md` step 13e leaves three texts to the web UI (ARCHITECTURE.md "Default TCP ports"): the manager
refuses a create's port proposal with `engine-ports-invalid` (`manager.ini` `[Node] EnginePorts` is no
range; `args` the value) or `no-free-port` (the range is full; `args` its two ends), and refuses an
address that a framework component holds with `AddressInUse` naming the component (`private-ai-bff`,
`private-ai-gateway`, `crates/manager/src/manager/service.rs` `BFF_NAME`, `GATEWAY_NAME`), by port alone
(`component_port_taken`) on an address save.

Today the web UI shows:

| Refusal | Where | Shown today | Why it is wrong |
|---|---|---|---|
| 422 `engine-ports-invalid` `[value]` | Create form | "The request was refused (engine-ports-invalid)." (`api-other`) | names a key, says nothing to do |
| 503 `no-free-port` `[first, last]` | Create form | "The request did not go through. Try again." (`request-failed`, not 422) | hides the cause |
| 409 `address-in-use` `["private-ai-bff"]` | Address save, profile switch | "The instance private-ai-bff already uses this address." | not an instance, and not the same address: the same port on any address |

`pai` prints the same refusals from `cli.toml` (`engine-ports-invalid` line 686, `no-free-port` line 444):
the web texts below name the same file and key in the same words. They differ on purpose in one way: the
web text ends with what to do on the page ("create again", "pick another port"), `pai` has no page.

## 1. Decisions

1. **Where.** The create refusals show in the Create form's existing alert (`Instances.tsx` line 1340,
   `role="alert"`): the form has no port control to mark, the proposal is the node's. The form keeps
   what was typed (profile, display name), so after editing `manager.ini` the user presses Create again:
   the key is read at each create, no restart (ARCHITECTURE.md "The engines' range"). The address
   refusals mark the Port field and fill the section's alert, as `address-in-use` does today
   (`InstanceAddress.tsx` `fieldOf`, 26.14); the profile switch shows its section's alert
   (`InstanceProfileSection.tsx` `refusalText`).
2. **A component gets a key of its own, from the bff** (bff change, below). The fe never compares a
   holder's name with `private-ai-bff`: two literal keys give two texts that name the component's file
   and key, and an instance whose display name happens to be `private-ai-bff` still reads as an
   instance. No `args`: the text sits beside the Port the user typed.
3. **Texts say the file, the section and the key, and what to do.** File names stay in the text (as
   `cli.toml` does); full paths do not (they differ per OS, and the administrator who edits
   `manager.ini` knows where it is). Values from `args` in plain quotes, so a blank value still reads.
4. **The instance holder's text changes too**: it said "this address", true, but not what to do.
5. **Status codes stay** (422, 503, 409). Preference: `engine-ports-invalid` is the node's fault, not the
   request's, so 503 would read truer; the fe does not branch on it, so it is not worth a contract change.

## 2. Strings (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `api-engine-ports-invalid` (new) | `The node cannot pick a port: EnginePorts in the [Node] section of manager.ini reads "{0}", which is not a port range. Write two ports from 1024 to 65535 joined by a dash, such as 23620-23699, then create again.` |
| `api-no-free-port` (new) | `Every port from {0} to {1}, the node's engine range, is taken. Remove an instance you no longer need, or widen EnginePorts in the [Node] section of manager.ini, then create again.` |
| `api-bff-port-in-use` (new) | `The web UI listens on this port (Listen in the [Bff] section of bff.ini), and an instance may not share it on any address. Pick another port.` |
| `api-gateway-port-in-use` (new) | `The gateway listens on this port (Listen in the [Gateway] section of gateway.ini), and an instance may not share it on any address. Pick another port.` |
| `api-address-in-use` (changed) | `The instance {0} already listens on this address and port. Pick another port.` |

`{0}` of `api-address-in-use` is the manager's `instance_display` (the label, else `llama.cpp :<port>`).

## 3. bff change (needed)

- `crates/bff/src/instances.rs` `write_failure`: `ClientError::AddressInUse(name)` answers 409
  `bff-port-in-use` `[]` when `name` is the web service's name, 409 `gateway-port-in-use` `[]` when it is
  the gateway's, and 409 `address-in-use` `[name]` otherwise, as today. It covers both routes that reach
  it (`PUT /api/instances/{id}/address` and `/profile`).
- The two names live in one place: the manager's private `BFF_NAME` and `GATEWAY_NAME` move to
  `pai-core` (the bff links `pai-core` only), for instance `pai_core::bff_cfg::SERVICE_NAME` and
  `pai_core::gateway_cfg::SERVICE_NAME`, the manager and the bff both reading them.
- The create needs nothing: `no-free-port` is 503 and `engine-ports-invalid` 422, both with their
  `args` (`refusal_answer`).
- Contract rows to update with it (by whoever keeps them): `fe/briefs/api-contract.md` lines 964 and 965,
  `crates/bff/README.md` line 142 and "The instance's profile and address", the create's row (422
  `engine-ports-invalid` `[value]`, 503 `no-free-port` `[first, last]`).

## 4. Accessibility (WCAG 2.2 AA)

- The alerts are the existing `role="alert"` lines, announced when they appear and not focused
  ([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages)). Focus stays where it is
  today on each surface (Create on the form; the Port field on the address save, as 26.14).
- The Port field marked as today: `aria-invalid="true"` and the text tied by `aria-describedby`
  ([3.3.1 Error Identification](https://www.w3.org/TR/WCAG22/#error-identification)); every text says
  how to fix it ([3.3.3 Error Suggestion](https://www.w3.org/TR/WCAG22/#error-suggestion)).
- No new control, colour or layout: nothing to measure for contrast or target size.

## 5. Acceptance criteria (prefix `35 P`, free in `fe/src` and the crates)

fe (Vitest, the reply stubbed):

1. **35 P.1** Create answered 422 `{"key":"engine-ports-invalid","args":["9-8"]}`: the form's one alert
   reads `api-engine-ports-invalid` filled with `9-8`; the chosen profile and the typed display name stay;
   no field is marked.
2. **35 P.2** Create answered 503 `{"key":"no-free-port","args":["23620","23699"]}`: the alert reads
   `api-no-free-port` filled with both ends (not `request-failed`); the form keeps what was typed.
3. **35 P.3** Address save answered 409 `{"key":"bff-port-in-use","args":[]}`: the Port field has
   `aria-invalid="true"`, its described-by text and the section's alert both read `api-bff-port-in-use`;
   the Port field has the focus.
4. **35 P.4** The same with `gateway-port-in-use` and `api-gateway-port-in-use`.
5. **35 P.5** Address save answered 409 `address-in-use` `["llama.cpp :23620"]`: the new
   `api-address-in-use` text with that name, on the Port field and the alert.
6. **35 P.6** Instance profile switch answered 409 with each of `bff-port-in-use`, `gateway-port-in-use`
   and `address-in-use` `["gpu-a"]`: the section's alert reads the matching text.
7. **35 P.7** `en_US.json` holds the four new keys and the changed one with the texts of section 2,
   word for word (no em-dash).

bff (`cargo test -p pai-bff`, the manager stubbed):

8. **35 P.8** `PUT /api/instances/{id}/address` refused `AddressInUse("private-ai-bff")`: 409
   `{"key":"bff-port-in-use","args":[]}`; `AddressInUse("private-ai-gateway")`: 409
   `gateway-port-in-use` `[]`; `AddressInUse("gpu-a")`: 409 `address-in-use` `["gpu-a"]`.
9. **35 P.9** `PUT /api/instances/{id}/profile` refused `AddressInUse("private-ai-bff")`: 409
   `bff-port-in-use` `[]`.
10. **35 P.10** The manager's component names come from the `pai-core` constants (the existing manager
    tests on `AddressInUse` naming the service stay green; no new manager test).

## 6. Out of scope

- The server profile save's `client-address-in-use` (`server.rs` line 814): it keeps the address rule,
  and "private-ai-bff already uses that address and port." is true there. A later slice can give it the
  same two keys.
- An unreadable `manager.ini` on create (the manager's `Io`): it keeps today's text.
- The manager refusing a display name equal to a component's name (residual ambiguity of decision 2 is
  in the manager's wire, not the web).
- `instance-new-note` (P5, already shipped).
