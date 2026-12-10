// Brief 35, criterion 35 P.7 (fe/briefs/35-port-refusals.md, section 2): the
// strings file holds the four new keys and the changed one with the brief's own
// words, and none of them has an em-dash (the project's rule, AGENTS.md).
import { expect, test } from 'vitest'
import strings from './strings/en_US.json'

const table: Record<string, string> = strings

test('35 P.7: en_US.json holds the four new port refusal keys and the changed address-in-use key with the brief’s English, word for word', () => {
  const want: Record<string, string> = {
    'api-engine-ports-invalid':
      'EnginePorts in the [Node] section of manager.ini reads "{0}", which is not a port range, so the node cannot pick a port for a new instance. Write two ports from 1024 to 65535 joined by a dash, such as 23620-23699.',
    'api-no-free-port':
      "Every port from {0} to {1}, the node's engine range, is taken. Remove an instance you no longer need, or widen EnginePorts in the [Node] section of manager.ini, then create again.",
    // 57 NS5d: the two port texts drop "an instance" (one rule on every page).
    'api-bff-port-in-use':
      'The web UI listens on this port (Listen in the [Bff] section of bff.ini), and nothing else may share it on any address. Pick another port.',
    'api-gateway-port-in-use':
      'The gateway listens on this port (Listen in the [Gateway] section of gateway.ini), and nothing else may share it on any address. Pick another port.',
    'api-address-in-use':
      'The instance {0} already listens on this address and port. Pick another port.',
  }
  const found = Object.fromEntries(
    Object.keys(want).map((key) => [key, table[key] ?? `(no ${key})`]),
  )
  expect(found, 'the five keys, with the brief’s words').toEqual(want)
  for (const [key, text] of Object.entries(found)) {
    expect(text, `${key}: no em-dash`).not.toContain('\u2014')
  }
})
