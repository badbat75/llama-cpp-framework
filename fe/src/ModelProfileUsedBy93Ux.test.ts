// Brief 93, section 3 (fe/briefs/93-model-profile-used-by.md, 93.7): the UX
// check's states for the Used by table of the model page, read from
// fe/ux/check.js as Hint92Ux.test.ts reads its own. The brief names no state
// key for the new 320 px and 200 % states, so these pins are by content: the
// states that select the table, the fold probe the one at 320 px carries, and
// the probe's own reads (scrollWidth against clientWidth). The check itself
// (the Playwright runs) is the designer's and the coder's; the test name cites
// the criterion.

import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const checkJs = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'check.js'),
  'utf8',
)

/** One state of STATES, from its name to the end of its object; '' when absent. */
function stateBlock(name: string): string {
  const start = checkJs.indexOf(`name: '${name}',`)
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n  },', start))
}

/** The names of every state in STATES, in file order. */
function stateNames(): string[] {
  return [...checkJs.matchAll(/name: '([^']+)',/g)].map((m) => m[1])
}

/** The body of a probe function, by its declared name; '' when absent. */
function probeBody(fn: string): string {
  const start = checkJs.search(new RegExp(`(async\\s+)?function\\s+${fn}\\b`))
  if (start < 0) return ''
  const end = checkJs.indexOf('\n}\n', start)
  return checkJs.slice(start, end < 0 ? undefined : end)
}

describe('93 section 3: the Used by table in the UX check', () => {
  test('93.7 (UX): three states select the Used by table: the list state of 93.2, a fold state read at 320 px and at 200 % text, and used-by-disabled (96.22)', () => {
    const tables = stateNames().filter((n) =>
      stateBlock(n).includes('table.used-by'),
    )
    expect(
      tables,
      'the list state, the fold state the 320 px and 200 % text read (the brief names no key), and used-by-disabled of brief 96.22',
    ).toHaveLength(3)
  })

  test('93.7 (UX): the fold state carries a probe, whose PROBES entry reads the table’s scrollWidth against its clientWidth', () => {
    const fold = stateNames().find(
      (n) =>
        stateBlock(n).includes('table.used-by') &&
        /probe: '[^']+'/.test(stateBlock(n)),
    )
    expect(
      fold,
      'a state that selects the table and runs a probe (the fold at 320 px, probing the table as 86c asks)',
    ).toBeDefined()
    const probe = /probe: '([^']+)'/.exec(stateBlock(fold!))?.[1] ?? ''
    const fn = new RegExp(`'${probe}':\\s*(\\w+)`).exec(checkJs)?.[1] ?? ''
    expect(fn, `PROBES holds '${probe}'`).not.toBe('')
    const body = probeBody(fn)
    expect(body, `${fn} is declared`).not.toBe('')
    expect(body, 'the probe reads the table’s scrollWidth').toMatch(
      /scrollWidth/,
    )
    expect(body, 'against the clientWidth of the same box').toMatch(
      /clientWidth/,
    )
    expect(body, 'the probe reads the Used by table').toMatch(/used-by/)
  })

  test('93.7 (UX): every state, the Used by ones included, is read at 320 px in 200 % text (the text pass is generic)', () => {
    expect(checkJs, 'the text pass has 200 % text at the text width').toMatch(
      /\['200%',\s*'html \{ font-size: 200% !important \}'\]/,
    )
    expect(checkJs, 'and the text pass runs over STATES').toMatch(
      /TEXT_MODES[\s\S]*for \(const \[mode, css\] of TEXT_MODES\)/,
    )
  })
})
