// Brief 77 (fe/briefs/77-gateway-keepalive.md section 8, criterion 77 KA.12,
// slice KA2d): the UX check sources of the gateway keepalive, fe/ux/stub.py
// (the gateway row's four keepalive members, the `gwrow` and `gqput` modes) and
// fe/ux/check.js (the four new states and the two existing ones that gain the
// four fields). The check itself is the designer's run (`npm --prefix fe/ux run
// check`); these pins read its sources, as NodeHistoryUx70.test.ts does.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const uxDir = join(import.meta.dirname, '..', 'ux')
const stub = readFileSync(join(uxDir, 'stub.py'), 'utf8')
const check = readFileSync(join(uxDir, 'check.js'), 'utf8')

/** The state of check.js named `name`, from its `name:` to its closing brace. */
function state(name: string): string {
  const from = check.indexOf(`name: '${name}',`)
  expect(from, `check.js has the state ${name}`).toBeGreaterThan(-1)
  return check.slice(from, check.indexOf('\n  },', from))
}

/** The stub's gateway figs shaping: the `if isinstance(figs, dict)` block of
 * `settings_read`, where `gwrow=` shapes the row. */
function figsBlock(): string {
  const from = stub.indexOf('figs = out["settings"].get("gateway")')
  expect(from, 'the gateway figs shaping is found').toBeGreaterThan(-1)
  const to = stub.indexOf('if GATEWAY_STORED:', from)
  expect(to, 'the block ends at the stored unit').toBeGreaterThan(from)
  return stub.slice(from, to)
}

/** The stub's `gqput=` handler for PUT /api/settings/gateway. */
function gqputRegion(): string {
  const from = stub.indexOf(
    'if p == "/api/settings/gateway" and STATE["gqput"] != "none":',
  )
  expect(from, 'the gqput handler is found').toBeGreaterThan(-1)
  const to = stub.indexOf(
    'if p == "/api/settings/gateway" and STATE["settingsput"] != "none":',
    from,
  )
  expect(to, 'the region ends at the settingsput handler').toBeGreaterThan(from)
  return stub.slice(from, to)
}

/** Each needle is in `s`, in the order given. */
function inOrder(s: string, label: string, ...needles: string[]): void {
  let at = -1
  for (const n of needles) {
    const i = s.indexOf(n)
    expect(i, `${label}: the step ${n} is there`).toBeGreaterThan(-1)
    expect(
      i,
      `${label}: the step ${n} comes after the previous one`,
    ).toBeGreaterThan(at)
    at = i
  }
}

describe('77 KA.12: fe/ux/stub.py the gateway keepalive', () => {
  test('77 KA.12 stub: the default gateway row gains the four keepalive members', () => {
    const from = stub.indexOf('"inFlight": {"effective": 32}')
    expect(from, 'the default gateway row is found').toBeGreaterThan(-1)
    const row = stub.slice(from, from + 500)
    expect(row).toMatch(
      /"keepalive":\s*\{"value":\s*None,\s*"effective":\s*True\}/,
    )
    expect(row).toMatch(/"keepaliveIdle":\s*\{"effective":\s*30\}/)
    expect(row).toMatch(/"keepaliveInterval":\s*\{"effective":\s*10\}/)
    expect(row).toMatch(/"keepaliveCount":\s*\{"effective":\s*3\}/)
  })

  test('77 KA.12 stub: gwrow=set and gwrow=odd send each figure value as a string', () => {
    const block = figsBlock()
    // The brief names the strings "48", "7200" and "90"; "each value" covers
    // the other figures too. A quoted literal per figure, or one `str(` at the
    // value's assignment, both send strings.
    const literal = (name: string) =>
      new RegExp(`["']${name}["']\\s*,\\s*["']\\d+["']`).test(block)
    const viaStr = /fig\["value"\]\s*=\s*str\(/.test(block)
    for (const name of [
      'inFlight',
      'queueLength',
      'queueWait',
      'bodySize',
      'affinityTtl',
    ]) {
      expect(
        literal(name) || viaStr,
        `${name} leaves the block as a string`,
      ).toBe(true)
    }
  })

  test('77 KA.12 stub: gwrow=set gives keepalive on with idle 120, interval 15 and count 5 as strings', () => {
    const block = figsBlock()
    expect(block, 'keepalive is given').toMatch(/["']keepalive["']/)
    // Section 8 gives `{value: true, effective: true}` for set. The coder may
    // write the literal True or tie the value to the mode (`== "set"` or
    // `!= "kaoff"`, the affinityTtl inline-conditional style), possibly via a
    // variable; within this block a boolean or those comparisons only shape
    // keepalive, so a block-level tie is both robust and specific.
    expect(block, 'set answers keepalive on').toMatch(
      /== *"set"|!= *"kaoff"|\bTrue\b/,
    )
    const pairs: [string, string][] = [
      ['keepaliveIdle', '120'],
      ['keepaliveInterval', '15'],
      ['keepaliveCount', '5'],
    ]
    for (const [name, value] of pairs) {
      expect(block, `${name} sent as the string "${value}"`).toMatch(
        new RegExp(`["']${name}["'][^\n]*["']${value}["']`),
      )
    }
  })

  test('77 KA.12 stub: gwrow=kaoff exists and answers keepalive false', () => {
    const block = figsBlock()
    expect(block, 'the kaoff mode is named').toContain('"kaoff"')
    // As test 3: the value may be a literal False or a mode tie that is false
    // for kaoff (`!= "kaoff"` or `== "set"`).
    expect(block, 'kaoff answers keepalive off').toMatch(
      /False|!= *"kaoff"|== *"set"/,
    )
  })

  test('77 KA.12 stub: gqput=kaidle answers 422 gateway-keepalive-idle-invalid with args 9 and field keepaliveIdle', () => {
    const region = gqputRegion()
    expect(region, 'the kaidle mode').toMatch(/"kaidle"/)
    expect(region, 'the 422').toMatch(/422/)
    expect(region).toMatch(/"gateway-keepalive-idle-invalid"/)
    expect(region).toMatch(/"args":\s*\[\s*"9"\s*\]/)
    expect(region).toMatch(/"field":\s*"keepaliveIdle"/)
  })

  test('77 KA.12 stub: the PUT handlers store the four keepalive members', () => {
    const tuples = [...stub.matchAll(/for name in \(([^)]*inFlight[^)]*)\)/g)]
    expect(
      tuples.length,
      'the gqput and the settingsput handlers store the figures',
    ).toBeGreaterThanOrEqual(2)
    for (const t of tuples) {
      for (const name of [
        'keepalive',
        'keepaliveIdle',
        'keepaliveInterval',
        'keepaliveCount',
      ]) {
        expect(t[1], `the stored names hold ${name}`).toContain(`"${name}"`)
      }
    }
  })
})

describe('77 KA.12: fe/ux/check.js states', () => {
  test('77 KA.12 check: settings-gateway-settings gains the keepalive box checked, On checked and disabled, idle 30 and the 60 line', () => {
    const s = state('settings-gateway-settings')
    expect(s).toContain(`'#gateway-settings-keepalive-box:checked'`)
    expect(s).toContain(
      `'#gateway-settings-keepalive-control:checked[disabled]'`,
    )
    expect(s).toContain(
      `'#gateway-settings-keepalive-idle-control[value="30"]'`,
    )
    // The derived line is pinned as `S['...'].replace('{0}', '60')` (the
    // affinity-ttl-exact precedent), so the window must cross the `{0}` brace.
    expect(s, 'the time line holds 60').toMatch(
      /#gateway-settings-keepalive-time'[\s\S]{0,100}?\b60\b/,
    )
  })

  test('77 KA.12 check: settings-gateway-settings-set gains the box unticked, On checked and enabled, the values 120 15 5, the 195 line and the KA.1 string', () => {
    const s = state('settings-gateway-settings-set')
    expect(s).toContain(`'#gateway-settings-keepalive-box:not(:checked)'`)
    expect(s, 'On checked').toMatch(
      /#gateway-settings-keepalive-control:checked/,
    )
    expect(s, 'On enabled').toMatch(
      /#gateway-settings-keepalive-control[^}]*:not\(\[disabled\]\)/,
    )
    expect(s, 'idle 120').toMatch(/keepalive[^']*value="120"/)
    expect(s, 'interval 15').toMatch(/keepalive[^']*value="15"/)
    expect(s, 'count 5').toMatch(/keepalive[^']*value="5"/)
    expect(s, 'the time line holds 195').toMatch(
      /#gateway-settings-keepalive-time'[\s\S]{0,100}?\b195\b/,
    )
    expect(s, 'KA.1: the string value reads').toContain(
      `'#gateway-settings-in-flight-control[value="48"]'`,
    )
  })

  test('77 KA.12 check: settings-gateway-keepalive-off runs gwrow=kaoff, On unchecked, idle disabled at 120 with its box disabled, the off line', () => {
    const s = state('settings-gateway-keepalive-off')
    expect(s).toContain("hash: '#/settings/gateway'")
    expect(s).toMatch(/set: '[^']*gwrow=kaoff/)
    expect(s, 'On unchecked').toMatch(
      /#gateway-settings-keepalive-control:not\(:checked\)/,
    )
    expect(s, 'idle disabled at 120').toMatch(
      /#gateway-settings-keepalive-idle-control\[disabled\]\[value="120"\]/,
    )
    expect(s, 'its box disabled').toMatch(/keepalive-idle-box\[disabled\]/)
    expect(s, 'the off line').toContain(
      "S['settings-gateway-keepalive-time-off']",
    )
  })

  test('77 KA.12 check: settings-gateway-keepalive-check unticks the idle box, types 5, Saves: the error under idle, the alert, the focus', () => {
    const s = state('settings-gateway-keepalive-check')
    expect(s).toContain("hash: '#/settings/gateway'")
    expect(s).toMatch(/set: '[^']*session=admin/)
    inOrder(
      s,
      'keepalive-check',
      "click: '#gateway-settings-keepalive-idle-box'",
      "fill: '#gateway-settings-keepalive-idle-control'",
      "click: '#gateway-settings-save'",
    )
    expect(s, 'typed 5').toMatch(
      /fill: '#gateway-settings-keepalive-idle-control',\s*value: '5'/,
    )
    expect(s, 'the error under idle').toMatch(/keepalive-idle-error/)
    expect(s, 'the section alert').toMatch(/role="alert"/)
    expect(s, 'focus on the idle input').toMatch(/keepalive-idle-control:focus/)
  })

  test('77 KA.12 check: settings-gateway-keepalive-check-off unticks the keepalive box, the idle box, types 5, unchecks On, Saves: the idle error and the focus on On', () => {
    const s = state('settings-gateway-keepalive-check-off')
    expect(s).toContain("hash: '#/settings/gateway'")
    expect(s).toMatch(/set: '[^']*session=admin/)
    inOrder(
      s,
      'keepalive-check-off',
      "click: '#gateway-settings-keepalive-box'",
      "click: '#gateway-settings-keepalive-idle-box'",
      "fill: '#gateway-settings-keepalive-idle-control'",
      "click: '#gateway-settings-keepalive-control'",
      "click: '#gateway-settings-save'",
    )
    expect(s, 'typed 5').toMatch(
      /fill: '#gateway-settings-keepalive-idle-control',\s*value: '5'/,
    )
    expect(s, 'idle error shown').toMatch(/keepalive-idle-error/)
    expect(s, 'focus on the On checkbox').toMatch(
      /#gateway-settings-keepalive-control:focus/,
    )
  })

  test('77 KA.12 check: settings-gateway-keepalive-refused runs gqput=kaidle, types 20, Saves: the refused 9 under the idle field', () => {
    const s = state('settings-gateway-keepalive-refused')
    expect(s).toContain("hash: '#/settings/gateway'")
    expect(s).toMatch(/set: '[^']*gqput=kaidle/)
    inOrder(
      s,
      'keepalive-refused',
      "click: '#gateway-settings-keepalive-idle-box'",
      "fill: '#gateway-settings-keepalive-idle-control'",
      "click: '#gateway-settings-save'",
    )
    expect(s, 'typed 20').toMatch(
      /fill: '#gateway-settings-keepalive-idle-control',\s*value: '20'/,
    )
    expect(s, 'the refused value 9 under the idle field').toMatch(
      /keepalive-idle-error[^}]{0,120}9/,
    )
  })
})
