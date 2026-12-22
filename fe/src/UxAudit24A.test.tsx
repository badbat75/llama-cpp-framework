// Brief 24 (fe/briefs/24-ux-audit.md, sections 4 and 5): 23 A7.1 (the instance
// page's back link), 23 A9.1 (the empty texts name their next step, each before
// its list's +), 23 A9.2 (a failed list read offers Read again, which repeats
// the read and puts the focus on the page's h1) and 23 A3.2 (the Models filter
// matches the ids of each row's usedBy). The sentences are written out as
// literals so that a wrong text in the strings file cannot pass by being read
// from the same place.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  before,
  en,
  fakeBff,
  reply,
  rowName,
  startAt,
  type BffOptions,
  type ModelProfile,
} from './test/bff.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

async function flushTasks(n = 2) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** A page of one list: its address, the fake option that answers its read, how
 * to say it is empty, its opener's finder and its h1. */
type List = {
  label: string
  hash: string
  option: 'serverProfiles' | 'modelProfiles' | 'instanceProfiles' | 'instances'
  route: string
  /** What an empty pool answers. */
  empty: unknown
  /** What a pool with one row answers. */
  one: unknown
  emptyKey: string
  emptyText: string
  failedKey: string
  opener: (main: HTMLElement) => HTMLElement
}

const LISTS: List[] = [
  {
    label: 'server profiles',
    hash: '#/profiles/server',
    option: 'serverProfiles',
    route: '/api/profiles/server',
    empty: [],
    one: [{ id: 'default', tags: [], usedBy: [] }],
    emptyKey: 'server-profiles-empty',
    emptyText: 'There are no server profiles yet: add one with the + below.',
    failedKey: 'server-profiles-failed',
    opener: (main) =>
      within(main).getByRole('button', { name: en('server-profiles-new') }),
  },
  {
    label: 'model profiles',
    hash: '#/profiles/model',
    option: 'modelProfiles',
    route: '/api/profiles/model',
    empty: [],
    one: [
      {
        id: 'Qwen3-27B',
        engine: 'llama.cpp',
        engineAvailable: true,
        engines: [{ id: 'llama.cpp', available: true }],
        model: '',
        usedBy: [],
      },
    ],
    emptyKey: 'model-profiles-empty',
    emptyText: 'There are no model profiles yet: add one with the + below.',
    failedKey: 'model-profiles-load-failed',
    opener: (main) =>
      within(main).getByRole('button', { name: en('model-profiles-new') }),
  },
  {
    label: 'instance profiles',
    hash: '#/profiles/instance',
    option: 'instanceProfiles',
    route: '/api/profiles/instance',
    empty: [],
    one: [{ id: 'small', server: 'default', models: [], usedBy: [] }],
    emptyKey: 'instance-profiles-empty',
    emptyText: 'There are no instance profiles yet: add one with the + below.',
    failedKey: 'instance-profiles-failed',
    opener: (main) =>
      within(main).getByRole('button', { name: en('instance-profiles-new') }),
  },
  {
    label: 'instances (the Overview)',
    hash: '#/',
    option: 'instances',
    route: '/api/instances',
    empty: [],
    one: [{ id: 'default', engine: 'llama.cpp', state: 'active' }],
    emptyKey: 'instances-empty',
    emptyText: 'No instances are configured: add one with the + below.',
    failedKey: 'instances-failed',
    opener: (main) =>
      within(main).getByRole('button', { name: en('instances-new') }),
  },
]

/** The page of `list` answering its read with `answer`; extra options last. */
function open(list: List, answer: unknown, extra: BffOptions = {}) {
  startAt(list.hash)
  const bff = fakeBff({
    serverProfiles: [],
    instanceProfiles: [],
    [list.option]: answer,
    ...extra,
  } as BffOptions)
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

// ── 23 A7.1: the instance page's back link ─────────────────────────────────

test('23 A7.1: the instance page has a chevron-left link instance-back to the Overview before its title row, and Tab goes the back link then the pencil', async () => {
  startAt('#/instances/default')
  fakeBff()
  render(<App />)
  const main = screen.getByRole('main')
  const h1 = await within(main).findByRole('heading', { level: 1 })
  const back = within(main).getByRole('link', { name: 'Overview' })
  expect(back.getAttribute('href'), 'to the Overview').toBe('#/')
  expect(before(back, h1), 'before the title row').toBe(true)
  const icon = back.querySelector('svg.icon')
  expect(icon, 'carries an icon').not.toBeNull()
  expect(icon!.getAttribute('aria-hidden'), 'a decorative one').toBe('true')
  expect(
    [...icon!.querySelectorAll('path')].map((p) => p.getAttribute('d')),
    'Lucide chevron-left (Icon.tsx)',
  ).toEqual(['m15 18-6-6 6-6'])
  const pencil = await within(main).findByRole('button', {
    name: en('instance-name-edit'),
  })
  const stops = [
    ...main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1',
  )
  expect(stops[0], 'the back link is the first stop of the page').toBe(back)
  expect(stops[1], 'then the pencil of the title row (17f2.8)').toBe(pencil)
})

test('23 A7.1: the back link is there with an instance that is not found too, so the way back is not the menu alone', async () => {
  startAt('#/instances/nosuch')
  fakeBff()
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByText(en('instance-gone'))
  expect(
    within(main).getByRole('link', { name: 'Overview' }).getAttribute('href'),
  ).toBe('#/')
})

// ── 23 A9.1: the empty texts ────────────────────────────────────────────────

test('23 A9.1: the four strings say their next step', () => {
  const table: Record<string, string> = strings
  expect(
    LISTS.map((l) => [l.emptyKey, table[l.emptyKey]]),
    'the strings file holds the sentences of the brief',
  ).toEqual(LISTS.map((l) => [l.emptyKey, l.emptyText]))
})

for (const list of LISTS) {
  test(`23 A9.1, ${list.label}: an empty list says its next step, and the list's + follows that text`, async () => {
    const { main } = open(list, list.empty)
    const text = await within(main).findByText(list.emptyText)
    const opener = list.opener(main)
    expect(before(text, opener), 'the + is after the text').toBe(true)
  })

  test(`23 A9.2, ${list.label}: a failed read is followed by read-again, which repeats the read, drops the failure and puts the focus on the page's h1 once the read answers`, async () => {
    let reads = 0
    const { bff, main } = open(list, () =>
      ++reads === 1
        ? reply(500, { key: 'client-other', args: [] })
        : reply(
            200,
            list.option === 'instanceProfiles' ? { rows: list.one } : list.one,
          ),
    )
    const failed = await within(main).findByText(en(list.failedKey))
    const again = within(main).getByRole('button', { name: 'Read again' })
    expect(before(failed, again), 'the button follows the failure').toBe(true)
    expect(again.tagName, 'a button').toBe('BUTTON')
    const asked = bff.to('GET', list.route).length
    press(again)
    await waitFor(() =>
      expect(bff.to('GET', list.route).length, 'the read is repeated').toBe(
        asked + 1,
      ),
    )
    await waitFor(() =>
      expect(
        within(main).queryByText(en(list.failedKey)),
        'the failure goes with the answer',
      ).toBeNull(),
    )
    await flushTasks()
    const h1 = within(main).getByRole('heading', { level: 1 })
    await waitFor(() =>
      expect(document.activeElement, 'the focus is on the h1').toBe(h1),
    )
    expect(
      within(main).queryAllByRole('button', { name: 'Read again' }),
      'no Read again once the list is read',
    ).toHaveLength(0)
  })
}

test('23 A9.2: read-again is the text of the strings file', () => {
  const table: Record<string, string> = strings
  expect(table['read-again']).toBe('Read again')
})

// ── 23 A3.2: the Models filter matches usedBy ids ───────────────────────────

function model(id: string, usedBy: string[]): ModelProfile {
  return {
    id,
    engine: 'llama.cpp',
    engineAvailable: true,
    engines: [{ id: 'llama.cpp', available: true }],
    model: '',
    usedBy,
  }
}

const ROWS: ModelProfile[] = [
  model('Qwen-A', ['office']),
  model('Coder-B', ['Lab', 'Office']),
  model('Old-C', []),
]

function shown(main: HTMLElement): string[] {
  const t = within(main).queryByRole('table', {
    name: en('model-profiles-title'),
  })
  if (t === null) return []
  return within(t)
    .getAllByRole('row')
    .filter((row) => within(row).queryAllByRole('columnheader').length === 0)
    .map((row) => rowName(row.querySelector('td, th')!))
}

test('23 A3.2: the filter also matches the ids in each row’s usedBy, letter case aside, and its status counts them as it counts the rest', async () => {
  startAt('#/profiles/model')
  fakeBff({ modelProfiles: ROWS })
  render(<App />)
  const main = screen.getByRole('main')
  const input = (await within(main).findByRole('searchbox', {
    name: en('model-profiles-filter-label'),
  })) as HTMLInputElement
  fireEvent.change(input, { target: { value: 'office' } })
  expect(shown(main), 'both rows an office profile lists').toEqual([
    'Qwen-A',
    'Coder-B',
  ])
  expect(
    within(main).getAllByRole('status')[0]!.textContent,
    'the count of the shown rows and the total',
  ).toBe(en('model-profiles-filter-count', '2', '3'))
  fireEvent.change(input, { target: { value: 'OFFICE' } })
  expect(shown(main), 'case aside').toEqual(['Qwen-A', 'Coder-B'])
  fireEvent.change(input, { target: { value: 'lab' } })
  expect(shown(main), 'the second id of a list').toEqual(['Coder-B'])
  fireEvent.change(input, { target: { value: 'qwen' } })
  expect(shown(main), 'the id of the row still matches').toEqual(['Qwen-A'])
})
