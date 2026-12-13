// Brief 78 (fe/briefs/78-gateway-under-node.md section 4, criteria GN.1, GN.2,
// GN.4 and GN.5, slice GN1ux): the UX check sources of the Gateway link moving
// under the node's name, fe/ux/check.js: the two new states
// `nav-gateway-under-node` and `nav-gateway-under-node-menu`, the changed
// `nav-no-gateway-menu`, the Settings group counting its two entries left, and
// no state left selecting the Gateway link inside the Settings list. The check
// itself is the designer's run (`npm --prefix fe/ux run check`); these pins
// read its sources, as GatewayKaUx77.test.ts and NodeHistoryUx70.test.ts do.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const uxDir = join(import.meta.dirname, '..', 'ux')
const check = readFileSync(join(uxDir, 'check.js'), 'utf8')

/** The state of check.js named `name`, from its `name:` to its closing brace. */
function state(name: string): string {
  const from = check.indexOf(`name: '${name}',`)
  expect(from, `check.js has the state ${name}`).toBeGreaterThan(-1)
  return check.slice(from, check.indexOf('\n  },', from))
}

/** Every state of the STATES array of check.js, from its `name:` line to its
 * closing brace, for the scan of the whole array. */
function allStates(): { name: string; text: string }[] {
  const from = check.indexOf('const STATES = [')
  expect(from, 'the STATES array is found').toBeGreaterThan(-1)
  const to = check.indexOf('\n]', from)
  expect(to, 'the STATES array closes').toBeGreaterThan(from)
  const body = check.slice(from, to)
  const out: { name: string; text: string }[] = []
  const re = /^ {4}name: '([^']+)',$/gm
  let m: RegExpExecArray | null
  while ((m = re.exec(body)) !== null) {
    const close = body.indexOf('\n  },', m.index)
    out.push({
      name: m[1],
      text: body.slice(m.index, close === -1 ? body.length : close),
    })
  }
  // A scan that finds no state would green every "no state" pin.
  expect(out.length, 'the scan reads the STATES array').toBeGreaterThan(200)
  return out
}

/** The text right after the first match of `re`: the marker a selector is
 * pinned with (a count, a text, an `absent`). */
function after(s: string, re: RegExp, label: string): string {
  const m = re.exec(s)
  expect(m, `${label}: the marker ${re.source} is there`).not.toBeNull()
  return s.slice(m!.index + m![0].length, m!.index + m![0].length + 160)
}

// The node's nested list, spelled as the NAV_HOST constant or written out.
const NESTED = String.raw`(?:\$\{NAV_HOST\}|#nav ul\[aria-labelledby="nav-host"\])`
// GN.1: the Gateway line as the first item of the nested list.
const GATEWAY_FIRST_LINE = new RegExp(
  `${NESTED} li:first-child\\s*>\\s*a\\[href="#/settings/gateway"\\]`,
)
// GN.5: the line is the current page of the gateway page.
const GATEWAY_CURRENT =
  /nav a\[aria-current="page"\]\[href="#\/settings\/gateway"\]/
// GN.5: the node link carries no aria-current there.
const NODE_NOT_CURRENT = /nav a#nav-host\[aria-current\]/
// GN.4: the Settings group holds Network and System only.
const SETTINGS_TWO = /ul\[aria-labelledby="nav-settings"\] a/

/** The four markers section 4 names for the two new states: the first nested
 * line named Gateway and counted once, the line current, the node not current,
 * the two Settings entries. */
function expectGatewayUnderNode(name: string, menu: boolean): void {
  const s = state(name)
  expect(s, `${name}: the page is the gateway's`).toContain(
    "hash: '#/settings/gateway'",
  )
  // The stub default, the gateway installed: no `settings=nogateway`.
  expect(s, `${name}: the stub default, gateway installed`).not.toContain(
    'nogateway',
  )
  expect(s, `${name}: it expects something`).toMatch(/expect: \[/)
  if (menu)
    expect(s, `${name}: the 320 px menu is opened first`).toContain(
      'menu: true',
    )

  expect(s, `${name}: the first nested line is the Gateway link`).toMatch(
    GATEWAY_FIRST_LINE,
  )
  expect(
    after(s, GATEWAY_FIRST_LINE, name),
    `${name}: the line is named Gateway`,
  ).toMatch(/text: S\['nav-node-gateway'\]|text: 'Gateway'/)
  expect(
    after(s, GATEWAY_FIRST_LINE, name),
    `${name}: the line is there once`,
  ).toContain('count: 1')

  expect(s, `${name}: the line is the current page`).toMatch(GATEWAY_CURRENT)
  expect(
    after(s, GATEWAY_CURRENT, name),
    `${name}: exactly one current link`,
  ).toContain('count: 1')

  expect(s, `${name}: the node link is not current`).toMatch(NODE_NOT_CURRENT)
  expect(
    after(s, NODE_NOT_CURRENT, name),
    `${name}: the node link carries no aria-current`,
  ).toContain('absent: true')

  expect(s, `${name}: the Settings group holds two entries`).toMatch(
    SETTINGS_TWO,
  )
  expect(after(s, SETTINGS_TWO, name), `${name}: the two entries`).toContain(
    'count: 2',
  )
}

describe('78 GN1ux: fe/ux/check.js the Gateway link under the node', () => {
  test('78 GN.1, GN.5: nav-gateway-under-node at #/settings/gateway, the stub default: the first nested line is the Gateway link, current, the node not current, the Settings group two', () => {
    expectGatewayUnderNode('nav-gateway-under-node', false)
  })

  test('78 GN.8, section 4: nav-gateway-under-node-menu is the same at the 320 px menu', () => {
    expectGatewayUnderNode('nav-gateway-under-node-menu', true)
  })
})

describe('78 GN1ux: fe/ux/check.js the states that lose the Gateway entry', () => {
  test('78 GN.2, section 4: nav-no-gateway-menu keeps the two Settings entries and the nav absence, and pins no Gateway link in the node nested list', () => {
    const s = state('nav-no-gateway-menu')
    // The Settings list count 2 stays.
    expect(s, 'the Settings group holds Network and System').toMatch(
      /ul\[aria-labelledby="nav-settings"\] a[^}]{0,120}?count: 2/,
    )
    // Its `nav a[href="#/settings/gateway"]` absence stays.
    expect(s, 'the nav holds no Gateway link').toMatch(
      /nav a\[href="#\/settings\/gateway"\][^}]{0,120}?absent: true/,
    )
    // The stub default has one instance (`list=one`), so the node's nested
    // list exists; the state pins no Gateway link inside it.
    expect(s, 'the nested list holds no Gateway link').toMatch(
      new RegExp(
        `${NESTED} a\\[href="#/settings/gateway"\\][^}]{0,120}?absent: true`,
      ),
    )
  })

  test('78 GN.4: settings-network-nav counts the two Settings entries left after the Gateway link left', () => {
    const s = state('settings-network-nav')
    expect(s, 'the Settings list is counted at two').toMatch(
      /(?:#nav-settings \+ ul a|ul\[aria-labelledby="nav-settings"\] a)[^}]{0,120}?count: 2/,
    )
    expect(s, 'no three-entry count remains').not.toMatch(
      /(?:#nav-settings \+ ul a|ul\[aria-labelledby="nav-settings"\] a)[^}]{0,120}?count: 3/,
    )
  })

  test('78 GN.4: no state selects the Gateway link inside the Settings list', () => {
    for (const { name, text } of allStates()) {
      // One selector string that scopes the gateway href to the Settings
      // list, in either spelling of the group (the id, the labelled list).
      for (const q of text.match(/'[^']*'|`[^`]*`/g) ?? []) {
        expect(
          q.includes('nav-settings') && q.includes('settings/gateway'),
          `the state ${name} no longer selects the Gateway link in the Settings list: ${q}`,
        ).toBe(false)
      }
    }
  })

  test('78 GN.10: the retired entry id nav-settings-gateway is nowhere in check.js', () => {
    expect(check).not.toContain('nav-settings-gateway')
  })
})
