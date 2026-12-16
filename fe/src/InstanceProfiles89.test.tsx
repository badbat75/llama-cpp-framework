// Brief 89 (fe/briefs/89-instance-profile-list-count.md), criteria 89.2 to
// 89.6: the instance profile list counts the configurations (Shadows) of a
// profile, read from the row's `shadowCount`, not its distinct models. The
// column, the 320 px muted line and the header share one function; a row
// without `shadowCount` falls back to `models.length`. The words are the
// user's: "1 configuration", "{0} configurations", "None", the header
// "Configurations".
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import { fakeBff, startAt, type InstanceProfile } from './test/bff.ts'

// `alpha` holds two configurations of one model, `beta` one, `gamma` none
// (its models list names one original, so only the count can say None).
const ROWS: InstanceProfile[] = [
  {
    id: 'alpha',
    name: 'Alpha',
    server: 'default',
    models: ['qwen'],
    shadowCount: 2,
    usedBy: [],
  },
  {
    id: 'beta',
    name: 'Beta',
    server: 'svc',
    models: ['gpt'],
    shadowCount: 1,
    usedBy: [],
  },
  {
    id: 'gamma',
    name: 'Gamma',
    server: 'svc',
    models: ['qwen'],
    shadowCount: 0,
    usedBy: [],
  },
]

const NAMES = {
  server: { default: 'Main server', svc: 'Edge server' },
  instance: {},
  model: {},
}

beforeEach(() => startAt('#/profiles/instance'))

afterEach(() => {
  cleanup()
  startAt('')
})

/** The app at the list page with the rows answered; the table is on screen. */
async function loaded(rows: InstanceProfile[]) {
  const bff = fakeBff({ instanceProfiles: rows, profileNames: NAMES })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 })
  await waitFor(() =>
    expect(
      main.querySelector('table.instance-profiles'),
      'the table',
    ).not.toBeNull(),
  )
  return { bff, main }
}

/** The body row whose name link reads `name`. */
function rowNamed(main: HTMLElement, name: string): HTMLElement {
  const link = within(main.querySelector('table.instance-profiles')!).getByRole(
    'link',
    { name },
  )
  const row = link.closest('tr')
  expect(row, `the row of ${name}`).not.toBeNull()
  return row as HTMLElement
}

/** The text of a row's cell, the buttons' text left out. */
function cellText(row: HTMLElement, index: number): string {
  const cell = row.querySelectorAll('td')[index]
  expect(cell, `cell ${index}`).toBeDefined()
  return (cell.textContent ?? '').replace(/\s+/g, ' ').trim()
}

test('89.3: the Configurations column header names the column, the one the Model profiles header used to read', async () => {
  const { main } = await loaded(ROWS)
  const headers = [
    ...main.querySelectorAll('table.instance-profiles thead th'),
  ].map((th) => (th.textContent ?? '').trim())
  expect(headers, 'the header of the third column').toContain('Configurations')
  expect(headers, 'the old header is gone').not.toContain('Model profiles')
})

test('89.2: the column reads 2 configurations for two configurations, 1 configuration for one, and None for none', async () => {
  const { main } = await loaded(ROWS)
  expect(cellText(rowNamed(main, 'Alpha'), 2), 'two configurations').toBe(
    '2 configurations',
  )
  expect(cellText(rowNamed(main, 'Beta'), 2), 'one configuration').toBe(
    '1 configuration',
  )
  const none = rowNamed(main, 'Gamma').querySelectorAll('td')[2]
  expect(none.textContent?.trim(), 'no configuration').toBe('None')
  expect(none.querySelector('.muted'), 'None stays muted').not.toBeNull()
})

/** The muted part of a row's name cell (shown at 320 px), its element. */
function mutedLine(main: HTMLElement, name: string): HTMLElement {
  const line = rowNamed(main, name).querySelector('td:first-child .muted')
  expect(line, `the muted line of ${name}`).not.toBeNull()
  return line as HTMLElement
}

test('89.4: the 320 px muted line holds the server profile link, then a .instance-profile-count reading "2 configurations"', async () => {
  const { main } = await loaded(ROWS)
  const line = mutedLine(main, 'Alpha')
  const link = line.querySelector('a')
  expect(link?.textContent, 'the server profile link').toBe('Main server')
  const count = line.querySelector('.instance-profile-count')
  expect(count, 'the count in its own element').not.toBeNull()
  expect(count?.textContent, 'the count').toBe('2 configurations')
  expect(count?.previousElementSibling, 'the count follows the link').toBe(link)
  expect(
    count?.closest('[aria-hidden="true"]'),
    'read by screen readers',
  ).toBeNull()
})

test('89.4: the muted line has no " · " separator: the count stands on its own line', async () => {
  const { main } = await loaded(ROWS)
  const text = mutedLine(main, 'Alpha').textContent ?? ''
  expect(text, 'the separator').not.toContain('·')
  expect(text.replace(/\s+/g, ' ').trim(), 'the words of the line').toMatch(
    /^Main server\s*2 configurations$/,
  )
})

test('89.4: the 320 px count reads "1 configuration" for one entry and "None" for none', async () => {
  const { main } = await loaded(ROWS)
  const one = mutedLine(main, 'Beta').querySelector('.instance-profile-count')
  expect(one, 'the count of one entry').not.toBeNull()
  expect(one?.textContent, 'one configuration').toBe('1 configuration')
  const none = mutedLine(main, 'Gamma').querySelector('.instance-profile-count')
  expect(none, 'the count of no entry').not.toBeNull()
  expect(none?.textContent, 'no configuration').toBe('None')
})

test('89.4: the muted line separates the server link from the count with a space (not "Main server2 configurations")', async () => {
  const { main } = await loaded(ROWS)
  const text = mutedLine(main, 'Alpha').textContent ?? ''
  expect(text, 'the link and the count, one space apart').toMatch(
    /^Main server\s+2 configurations$/,
  )
})

test('89.4: a profile with no server has no count in its name cell (Alpha, with a server, has one)', async () => {
  const { main } = await loaded([
    ...ROWS,
    {
      id: 'orphan',
      name: 'Orphan',
      server: '',
      models: ['a'],
      shadowCount: 2,
      usedBy: [],
    },
  ])
  expect(
    rowNamed(main, 'Alpha').querySelector(
      'td:first-child .instance-profile-count',
    ),
    'positive control: the count of a row with a server',
  ).not.toBeNull()
  expect(
    rowNamed(main, 'Orphan').querySelector(
      'td:first-child .instance-profile-count',
    ),
    'no server, no count line',
  ).toBeNull()
})

// The narrow block of the sheet (`@media (max-width: 479.98px)`) that holds
// `marker`, its body; '' when none. Comments are stripped first.
const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

function narrowBlockHolding(marker: string): string {
  const at = CSS.indexOf(marker)
  if (at < 0) return ''
  const start = CSS.lastIndexOf('@media', at)
  if (start < 0 || !/max-width:\s*479/.test(CSS.slice(start, at))) return ''
  const open = CSS.indexOf('{', start)
  let depth = 0
  for (let i = open; i < CSS.length; i++) {
    if (CSS[i] === '{') depth++
    if (CSS[i] === '}') {
      depth--
      if (depth === 0) return CSS.slice(open + 1, i)
    }
  }
  return ''
}

/** The rule of `body` whose selector names the count, undefined when none. */
function countRule(body: string) {
  return [...body.matchAll(/([^{}]+)\{([^{}]*)\}/g)].find((m) =>
    m[1]!.includes('.instance-profile-count'),
  )
}

/** One declaration's value of a rule body, '' when it is not declared. */
function decl(rule: RegExpMatchArray | undefined, name: string): string {
  const m = rule?.[2]?.match(new RegExp(`(?:^|;)\\s*${name}\\s*:\\s*([^;]+)`))
  return m ? m[1]!.trim() : ''
}

test('89.4: the narrow block gives .instance-profile-count display: block and overflow-wrap: normal', () => {
  const rule = countRule(
    narrowBlockHolding('.instance-profiles tbody td:first-child .muted'),
  )
  expect(rule, 'a rule for the count in the narrow block').toBeDefined()
  expect(decl(rule, 'display'), 'its display').toBe('block')
  expect(decl(rule, 'overflow-wrap'), 'its overflow-wrap').toBe('normal')
})

test('89.4: the count rule never sets white-space: nowrap (the table would scroll sideways at 320 px)', () => {
  const rule = countRule(
    narrowBlockHolding('.instance-profiles tbody td:first-child .muted'),
  )
  expect(rule, 'a rule for the count in the narrow block').toBeDefined()
  expect(decl(rule, 'white-space'), 'its white-space').not.toBe('nowrap')
})

test('89.4: the narrow block gives the name cell padding-inline-end: 8px (the table fits its 286 px box at 320 px)', () => {
  const body = narrowBlockHolding(
    '.instance-profiles tbody td:first-child .muted',
  )
  const rule = [...body.matchAll(/([^{}]+)\{([^{}]*)\}/g)].find((m) =>
    m[1]!
      .split(',')
      .map((s) => s.trim())
      .includes('.instance-profiles tbody td:first-child'),
  )
  expect(rule, 'a rule for the name cell in the narrow block').toBeDefined()
  expect(decl(rule, 'padding-inline-end'), 'its padding-inline-end').toBe('8px')
})

test('89.2: a row with no shadowCount counts its models: two models read 2 configurations', async () => {
  const { main } = await loaded([
    {
      id: 'legacy',
      name: 'Legacy',
      server: 'default',
      models: ['a', 'b'],
      usedBy: [],
    },
  ])
  expect(cellText(rowNamed(main, 'Legacy'), 2)).toBe('2 configurations')
})

test('89.2: the count comes from shadowCount, not from the models list: one model with zero configurations reads None', async () => {
  const { main } = await loaded([
    {
      id: 'odd',
      name: 'Odd',
      server: 'default',
      models: ['a'],
      shadowCount: 0,
      usedBy: [],
    },
  ])
  expect(cellText(rowNamed(main, 'Odd'), 2)).toBe('None')
})

test('89.2: en_US.json holds the two configuration words and the Configurations header, and no retired model count key', () => {
  const table: Record<string, string> = strings
  expect(table['instance-profiles-configurations-count-one']).toBe(
    '1 configuration',
  )
  expect(table['instance-profiles-configurations-count']).toBe(
    '{0} configurations',
  )
  expect(table['instance-profiles-column-models']).toBe('Configurations')
  expect(Object.keys(table), 'the retired keys').not.toContain(
    'instance-profiles-models-count',
  )
  expect(Object.keys(table), 'the retired singular key').not.toContain(
    'instance-profiles-models-count-one',
  )
})
