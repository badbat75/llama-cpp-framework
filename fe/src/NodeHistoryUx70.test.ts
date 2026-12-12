// Brief 70 (fe/briefs/70-node-metrics.md section 4, MT.27, slice M6B3): the UX
// states of the node page's Usage history, in fe/ux/stub.py (the replies of
// /api/node/metrics/history) and fe/ux/check.js (the states at 1280 and 320 px).
// The check itself is the designer's run (`npm --prefix fe/ux run check`); these
// pins read its sources.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const uxDir = join(import.meta.dirname, '..', 'ux')
const stub = readFileSync(join(uxDir, 'stub.py'), 'utf8')
const check = readFileSync(join(uxDir, 'check.js'), 'utf8')
const en = JSON.parse(
  readFileSync(join(import.meta.dirname, 'strings', 'en_US.json'), 'utf8'),
) as Record<string, string>

/** The state of check.js named `name`, from its `name:` to its closing brace. */
function state(name: string): string {
  const from = check.indexOf(`name: '${name}',`)
  expect(from, `check.js has the state ${name}`).toBeGreaterThan(-1)
  return check.slice(from, check.indexOf('\n  },', from))
}

/** The stub's handling of the history route: from its test to the next route. */
function historyRoute(): string {
  const m = /if p == ["']\/api\/node\/metrics\/history["']/.exec(stub)
  expect(m, 'stub.py routes /api/node/metrics/history').not.toBeNull()
  const rest = stub.slice(m!.index + 10)
  const next = rest.search(/\n {8}if p(\.| ==)/)
  return stub.slice(m!.index, next === -1 ? undefined : m!.index + 10 + next)
}

describe('70 MT.27: fe/ux/stub.py /api/node/metrics/history', () => {
  test('the STATE has a `history` key, default `ok`', () => {
    expect(stub).toMatch(/"history":\s*"ok"/)
  })

  test('the route names every history= mode of MT.27', () => {
    const route = historyRoute()
    expect(route).toContain('STATE["history"]')
    for (const v of ['ok', 'empty', 'failed', 'down'])
      expect(route, `mode ${v}`).toContain(`"${v}"`)
  })

  test('failed answers 502 client-other, down 503 metrics-unavailable', () => {
    const route = historyRoute()
    expect(route).toContain('502')
    expect(route).toContain('"client-other"')
    expect(route).toContain('503')
    expect(route).toContain('"metrics-unavailable"')
  })

  test('a 200 answer has the bff shape: range, step, series of {name, points}', () => {
    const route = `${historyRoute()}\n${stub}`
    expect(historyRoute()).toContain('"series"')
    expect(historyRoute()).toContain('"range"')
    expect(historyRoute()).toContain('"step"')
    expect(route).toContain('"points"')
    for (const k of ['"t"', '"min"', '"avg"', '"max"'])
      expect(route, `point key ${k}`).toContain(k)
  })

  test('the default answer has the five series: cpu, ram and a vram:<pci> per card of node=live', () => {
    expect(stub).toContain('"cpu"')
    expect(stub).toContain('"ram"')
    expect(stub).toMatch(/f?"vram:/)
    for (const pci of ['0000:03:00.0', '0000:07:00.0', '0000:80:00.0'])
      expect(stub, `a series for ${pci}`).toContain(pci)
  })

  test('the points are 720 with step 120 and a run of 30 gaps (null) in the middle', () => {
    expect(stub).toMatch(/720/)
    expect(stub).toMatch(/"step":\s*120|step\s*=\s*120/)
    expect(stub).toMatch(/\b30\b/)
    expect(historyRoute() + stub).toMatch(/None/)
    expect(stub, 'a gap run is built, not typed').toMatch(
      /range\(\s*720\s*\)|\*\s*720|720\s*\*/,
    )
  })

  test('empty answers no series', () => {
    expect(historyRoute()).toMatch(/"series":\s*\[\]/)
  })
})

describe('70 MT.27: fe/ux/check.js states', () => {
  const cases: [string, string][] = [
    ['node-history', 'history=ok'],
    ['node-history-empty', 'history=empty'],
    ['node-history-failed', 'history=failed'],
    ['node-history-figures', 'history=ok'],
  ]
  for (const [name, setting] of cases) {
    test(`${name}: hash #/node, set ${setting}, admin session`, () => {
      const s = state(name)
      expect(s).toContain("hash: '#/node'")
      expect(s).toMatch(/set: '[^']*session=admin/)
      expect(s).toMatch(new RegExp(`set: '[^']*${setting}`))
      expect(s, 'it expects something').toMatch(/expect: \[/)
    })
  }

  test('the history states run on node=live, so the cards have series', () => {
    for (const n of [
      'node-history',
      'node-history-empty',
      'node-history-failed',
      'node-history-figures',
    ])
      expect(state(n), n).toMatch(/set: '[^']*node=live/)
  })

  test('node-usage-unavailable sets metrics=down&history=down&probe=node', () => {
    const s = state('node-usage-unavailable')
    expect(s).toContain("hash: '#/node'")
    expect(s).toMatch(/set: '[^']*metrics=down/)
    expect(s).toMatch(/set: '[^']*history=down/)
    expect(s).toMatch(/set: '[^']*probe=node/)
  })

  test('each history state expects its text from en_US.json', () => {
    expect(state('node-history')).toContain("S['node-history-title']")
    expect(state('node-history-empty')).toContain("S['node-history-empty']")
    expect(state('node-history-failed')).toContain("S['node-history-failed']")
    expect(state('node-history-figures')).toContain("S['node-history-figures']")
  })

  test('node-history expects a chart per series (h3 of the CPU) and the summary', () => {
    const s = state('node-history')
    expect(s).toContain("S['node-usage-cpu']")
  })

  test('node-history-figures opens the CPU Figures details by a click', () => {
    const s = state('node-history-figures')
    expect(s).toMatch(/open:\s*\{[^}]*click:[^}]*(details|summary)/s)
    expect(s, 'the table shows once open').toMatch(/table/)
  })

  test('the keys the states name exist in en_US.json', () => {
    for (const k of [
      'node-history-title',
      'node-history-empty',
      'node-history-failed',
      'node-history-figures',
      'node-usage-cpu',
    ])
      expect(en[k], k).toBeTruthy()
  })

  test('the reset query of load() puts history=ok back for the next state', () => {
    expect(check).toMatch(/&history=ok[&']/)
  })
})

describe('70 history review: the reset query', () => {
  test('load() resets the stub with metrics=live so a state never inherits the last one', () => {
    const m = check.match(/for \(const q of \[\s*'([^']*)'/)
    expect(m, 'the reset query is found').not.toBeNull()
    expect(m![1]).toMatch(/(^|&)metrics=live(&|$)/)
  })
})
