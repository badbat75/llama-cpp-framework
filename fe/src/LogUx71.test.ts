// Brief 71 (fe/briefs/71-log-screen.md sections 6 and 8, slice LV7U): the UX
// states of the log screen, in fe/ux/stub.py (the replies of /api/logs/) and
// fe/ux/check.js (the states at 1280 and 320 px). The check itself is the
// designer's run (`npm --prefix fe/ux run check`); these pins read its sources.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const uxDir = join(import.meta.dirname, '..', 'ux')
const stub = readFileSync(join(uxDir, 'stub.py'), 'utf8')
const check = readFileSync(join(uxDir, 'check.js'), 'utf8')

/** The logs= values the stub answers (the STATE key `logs`). */
const VALUES = [
  'lines',
  'truncated',
  'empty',
  '404',
  'unavailable',
  'failed',
  'held',
]

/** The state of check.js named `name`, from its `name:` to its closing brace. */
function state(name: string): string {
  const from = check.indexOf(`name: '${name}',`)
  expect(from, `check.js has the state ${name}`).toBeGreaterThan(-1)
  return check.slice(from, check.indexOf('\n  },', from))
}

/** The stub's handling of /api/logs/: from the route's test to the next
 * top-level route of do_GET; one text, white space dropped. */
function logsRoute(): string {
  const m = /if p\.startswith\(["']\/api\/logs\/["']\)/.exec(stub)
  expect(m, 'stub.py routes /api/logs/').not.toBeNull()
  const from = m!.index
  const rest = stub.slice(from + 10)
  const next = rest.search(/\n {8}if p(\.| ==)/)
  return stub.slice(from, next === -1 ? undefined : from + 10 + next)
}

describe('71 LV7U: fe/ux/stub.py /api/logs/', () => {
  test('the STATE has a `logs` key, default `lines`', () => {
    expect(stub).toMatch(/"logs":\s*"lines"/)
  })

  test('every logs= value is named in the route', () => {
    const route = logsRoute()
    for (const v of VALUES) expect(route, `value ${v}`).toContain(`"${v}"`)
  })

  test('a 200 answer has lines of {time, text}, cursor and truncated, the bff shape', () => {
    const route = logsRoute()
    expect(route).toContain('"lines"')
    expect(route).toContain('"time"')
    expect(route).toContain('"text"')
    expect(route).toContain('"truncated"')
    expect(route).toContain('"cursor"')
  })

  test('the lines include a null time, two dates and a long unbroken path', () => {
    const from = stub.indexOf('LOG_LINES = ')
    expect(from, 'stub.py defines LOG_LINES').toBeGreaterThan(-1)
    const end = stub.indexOf('\n\n', from)
    const table = stub.slice(from, end === -1 ? undefined : end)
    expect(table).toMatch(/"time":\s*None/)
    const days = new Set(
      [...table.matchAll(/"time":\s*"(\d{4}-\d{2}-\d{2})T/g)].map((m) => m[1]),
    )
    expect(days.size, 'two UTC dates give a date row').toBeGreaterThanOrEqual(2)
    expect(table, 'a path of 80+ characters with no space').toMatch(
      /\/[A-Za-z0-9_./-]{80,}/,
    )
  })

  test('404 answers 404 log-unknown, unavailable 503 log-unavailable, failed 500 or 502', () => {
    const route = logsRoute()
    expect(route).toContain('"log-unknown"')
    expect(route).toContain('404')
    expect(route).toContain('"log-unavailable"')
    expect(route).toContain('503')
    expect(route).toMatch(/50[02]/)
  })

  test('held waits HOLD_S before the answer', () => {
    expect(logsRoute()).toContain('HOLD_S')
  })

  test('the empty answer has no lines and truncated is true for truncated', () => {
    const route = logsRoute()
    expect(route).toMatch(/"lines":\s*\[\]/)
    expect(route).toMatch(/"truncated":\s*True/)
  })

  test('GET /api/logs/<log>/download answers plain text with an attachment disposition', () => {
    const route = logsRoute()
    expect(route).toContain('/download')
    expect(route).toContain('text/plain')
    expect(route).toContain('Content-Disposition')
    expect(route).toContain('attachment; filename=')
  })

  test('the instance list has enough instances for a long pill (a long label or id)', () => {
    expect(stub).toContain('INSTANCES_MANY')
  })
})

describe('71 LV7U: fe/ux/check.js states', () => {
  const cases: [string, string, string][] = [
    ['logs-lines', '#/logs/instance/default', 'logs=lines'],
    ['logs-truncated', '#/logs/instance/default', 'logs=truncated'],
    ['logs-empty', '#/logs/instance/default', 'logs=empty'],
    ['logs-unknown-route', '#/logs/zzz', ''],
    ['logs-404', '#/logs/instance/default', 'logs=404'],
    ['logs-unavailable', '#/logs/instance/default', 'logs=unavailable'],
    ['logs-failed', '#/logs/instance/default', 'logs=failed'],
    ['logs-loading', '#/logs/instance/default', 'logs=held'],
    ['instance-show-log', '#/instances/default', ''],
  ]
  for (const [name, hash, setting] of cases) {
    test(`${name}: hash ${hash}${setting ? `, set ${setting}` : ''}, admin session`, () => {
      const s = state(name)
      expect(s).toContain(`hash: '${hash}'`)
      expect(s).toMatch(/set: '[^']*session=admin/)
      if (setting) expect(s).toMatch(new RegExp(`set: '[^']*${setting}`))
      expect(s, 'it expects something').toMatch(/expect: \[/)
    })
  }

  test('logs-lines runs with list=many so a long pill shows', () => {
    expect(state('logs-lines')).toMatch(/set: '[^']*list=many/)
  })

  test('the states with a log read prove the heading, the failures prove their texts', () => {
    expect(state('logs-lines')).toContain('#page-heading')
    expect(state('logs-empty')).toContain("S['logs-empty']")
    expect(state('logs-truncated')).toContain("S['logs-truncated']")
    expect(state('logs-404')).toContain("S['api-log-unknown']")
    expect(state('logs-unknown-route')).toContain("S['api-log-unknown']")
    expect(state('logs-unavailable')).toContain("S['api-log-unavailable']")
    expect(state('logs-failed')).toContain("S['logs-failed']")
    expect(state('instance-show-log')).toContain("S['instance-show-log']")
  })

  test('the reset query of load() puts logs=lines back for the next state', () => {
    expect(check).toMatch(/&logs=lines[&']/)
  })
})

describe('71 design review (r717074): UX check expectations', () => {
  test('logs-loading expects the box-sized skeleton main .logs-skeleton, not the generic .skeleton-box', () => {
    const s = state('logs-loading')
    expect(s).toContain("selector: 'main .logs-skeleton'")
    expect(s).not.toContain('.skeleton-box')
  })
})
