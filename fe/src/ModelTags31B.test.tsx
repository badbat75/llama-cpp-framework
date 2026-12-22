// Brief 31, slice B (fe/briefs/31-model-tags.md, section 4): the tags of a model
// profile in the Models list (B.1, B.2), the filter that matches a tag (B.3),
// the tag suggestions of the pill on the instance page and the model profile
// page (B.4, B.5). The whole app renders against a fake bff; "31 B.n" is the
// brief's criterion n. B.6 is the UX check (fe/ux/check.js), not a jsdom test.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  before,
  en,
  fakeBff,
  held,
  instanceName,
  modelProfileDoc,
  reply,
  startAt,
  type BffOptions,
  type ModelProfile,
} from './test/bff.ts'

beforeEach(() => {
  startAt('#/profiles/model')
})

afterEach(async () => {
  // A hash set lands as a hashchange in a task of its own.
  await new Promise((r) => setTimeout(r, 0))
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Fixtures and helpers ──────────────────────────────────────────────────

/** The sheet as text, the way Reflow.test.ts reads it: comments dropped. */
const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

/** A model profile row of the IP5 shape, carrying its tags. */
function row(id: string, model: string, tags: unknown): ModelProfile {
  return {
    id,
    engine: 'llama.cpp',
    engineAvailable: true,
    model,
    usedBy: [],
    tags,
  } as unknown as ModelProfile
}

/** The two rows of 31 B.3: the first is tagged coding, the second is not. */
const TWO: ModelProfile[] = [
  row('Qwen3-27B', '/m/qwen/Qwen3-27B-Q8_0.gguf', ['coding']),
  row('Old-Coder', '', ['fast']),
]

/** The Models list, read through the fake; main and the table. */
async function openList(modelProfiles: BffOptions['modelProfiles']) {
  const bff = fakeBff({ modelProfiles })
  render(<App />)
  const main = screen.getByRole('main')
  const table = await within(main).findByRole('table', {
    name: en('model-profiles-title'),
  })
  return { bff, main, table }
}

/** The filter field of the list. */
function filterField(main: HTMLElement): HTMLInputElement {
  return within(main).getByRole('searchbox', {
    name: en('model-profiles-filter-label'),
  }) as HTMLInputElement
}

/** The `tr` whose name link says `id`, or null. */
function rowOf(table: HTMLElement, id: string): HTMLElement | null {
  const link = within(table).queryByRole('link', { name: id })
  return link === null ? null : link.closest('tr')
}

/** The declarations of the one leaf rule whose selector is exactly `sel`. */
function leafRule(sel: string): Record<string, string> {
  const hits = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter(
    (m) => (m[1] ?? '').trim() === sel,
  )
  expect(hits.length, `one top-level rule for ${sel}`).toBe(1)
  const out: Record<string, string> = {}
  for (const d of (hits[0]![2] ?? '').split(';')) {
    const i = d.indexOf(':')
    if (i > 0)
      out[d.slice(0, i).trim()] = d
        .slice(i + 1)
        .trim()
        .replace(/\s+/g, ' ')
  }
  return out
}

/** The options the pill's list holds now. */
function shownOptions(): string[] {
  const list = screen.getByRole('listbox', {
    name: en('instance-tag-suggestions'),
  })
  return within(list)
    .getAllByRole('option')
    .map((o) => (o.textContent ?? '').trim())
}

/** The tag suggestions list of the pill, shown after ArrowDown on the box. */
async function suggestions(box: HTMLElement): Promise<string[]> {
  fireEvent.keyDown(box, { key: 'ArrowDown', code: 'ArrowDown' })
  const list = await screen.findByRole('listbox', {
    name: en('instance-tag-suggestions'),
  })
  return within(list)
    .getAllByRole('option')
    .map((o) => (o.textContent ?? '').trim())
}

// ── 31 B.1: the tags in the name cell ─────────────────────────────────────

test('31 B.1: a row with tags has one span.profile-tags in its name cell, after the name and the engine line, reading Tags: coding, fast; the link and the delete keep their names', async () => {
  const { main, table } = await openList(TWO)
  const r = rowOf(table, 'Qwen3-27B')!
  const cell = r.querySelector('td')!
  const tags = cell.querySelector<HTMLElement>('span.profile-tags')
  expect(tags, 'the tags span in the name cell').not.toBeNull()
  expect(tags!.textContent?.trim(), 'the hidden prefix, then the tags').toBe(
    `${en('model-profiles-tags')} coding`,
  )
  const engine = cell.querySelector('span.muted')
  expect(engine, 'the muted engine line (121 MP121.3)').not.toBeNull()
  expect(before(cell.querySelector('a')!, tags!), 'after the name').toBe(true)
  expect(before(engine!, tags!), 'after the engine line').toBe(true)
  expect(
    within(main).getByRole('link', { name: 'Qwen3-27B' }),
    'the link keeps its name',
  ).toBeTruthy()
})

test('31 B.1: a row without tags has no tags span, and a malformed tags member reads as none while the list still loads', async () => {
  const { table } = await openList([
    row('Qwen3-27B', '/m/q.gguf', 'coding'),
    row('Old-Coder', '', [7]),
    row('Plain', '', undefined),
  ])
  for (const id of ['Qwen3-27B', 'Old-Coder', 'Plain']) {
    const r = rowOf(table, id)
    expect(r, `the row ${id} is listed`).not.toBeNull()
    expect(
      r!.querySelector('.profile-tags'),
      `no tags span in ${id}`,
    ).toBeNull()
  }
})

// ── 31 B.2: the look of the span ──────────────────────────────────────────

test('31 B.2: .profile-tags is a block in the muted colour at the small size, breaks anywhere, and no rule of a media query gives it a look', () => {
  const rule = leafRule('.profile-tags')
  expect(rule.display).toBe('block')
  expect(rule.color).toBe('var(--muted)')
  expect(rule['font-size']).toBe('var(--fs-sm)')
  expect(rule['overflow-wrap']).toBe('anywhere')
  const inMedia = [...CSS.matchAll(/@media[^{]*\{([\s\S]*?)\}\s*\}/g)].filter(
    (m) => /profile-tags/.test(m[1] ?? ''),
  )
  expect(inMedia, 'no profile-tags rule inside a media query').toEqual([])
})

// ── 31 B.3: the filter reads the tags ─────────────────────────────────────

test('31 B.3: a filter text that is one tag, in any case, shows the row tagged with it and no other; the count, the clear and the hint follow', async () => {
  const { main, table } = await openList(TWO)
  const input = filterField(main)
  expect(description(input), 'the hint names the tag').toBe(
    'Name, tag, model file or instance profile; case does not matter.',
  )
  fireEvent.change(input, { target: { value: 'CODING' } })
  await waitFor(() =>
    expect(filterStatus(main).textContent).toBe(
      en('model-profiles-filter-count', '1', '2'),
    ),
  )
  expect(rowOf(table, 'Qwen3-27B'), 'the tagged row shows').not.toBeNull()
  expect(
    rowOf(table, 'Old-Coder'),
    'the untagged row is filtered out',
  ).toBeNull()
  fireEvent.click(
    within(main).getByRole('button', {
      name: en('model-profiles-filter-clear'),
    }),
  )
  await waitFor(() => expect(rowOf(table, 'Old-Coder')).not.toBeNull())
})

test('31 B.3: a text spanning two tags, coding, fast, matches no row: the list says none match', async () => {
  const { main } = await openList(TWO)
  fireEvent.change(filterField(main), { target: { value: 'coding, fast' } })
  expect(within(main).getByText(en('model-profiles-no-match'))).toBeTruthy()
})

/** The filter's status line (the page has more than one). */
function filterStatus(main: HTMLElement): HTMLElement {
  const all = within(main).getAllByRole('status')
  return all.find((el) => /shown/.test(el.textContent ?? '')) ?? all[0]!
}

/** The description of an element, its aria-describedby texts joined. */
function description(el: HTMLElement): string {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
}

// ── 31 B.4 and B.5: the suggestions of the pill ───────────────────────────

/** The instances of the fixture: the page's own tags and the other node's. */
const TAG_ITEM = {
  id: 'default',
  engine: 'llama.cpp',
  state: 'active',
  port: 8080,
  tags: ['edge', 'v2', 'gpu'],
  instanceTags: ['v2', 'gpu'],
}
const ITEM_B = {
  id: 'b',
  engine: 'llama.cpp',
  state: 'inactive',
  port: 8081,
  tags: ['fast', 'gpu'],
  instanceTags: ['fast'],
}

/** The server profiles: `edge` is shown on the instance, `arm` and `zz-top` are not. */
const SERVERS = [
  { id: 'default', tags: ['edge'], instance: 'default' },
  { id: 'big', tags: ['arm', 'zz-top'], instance: null },
]

/** The model profiles: `coding` is the one the model page shows. */
const MODELS = [row('Qwen3-27B', '', ['arm', 'coding'])]

/** The instance page's pill opened: the box, from the Add tag button. */
async function instancePill(options: BffOptions): Promise<{
  bff: ReturnType<typeof fakeBff>
  main: HTMLElement
  box: HTMLElement
}> {
  startAt('#/instances/default')
  const bff = fakeBff({
    instances: [TAG_ITEM, ITEM_B],
    boot: { read: () => reply(200, { enabled: true }) },
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await screen.findByRole('heading', { level: 1, name: instanceName(TAG_ITEM) })
  const group = await within(main).findByRole('group', {
    name: en('instance-tags-own'),
  })
  fireEvent.click(
    within(group).getByRole('button', { name: en('instance-tag-add') }),
  )
  const box = await within(group).findByRole('combobox', {
    name: en('instance-tag-new'),
  })
  return { bff, main, box }
}

test('31 B.4: the pill suggests the union of the instances, server and model profile tags, each once, without the tags shown, sorted; it reads each profile list once and no instance list', async () => {
  const { bff, box } = await instancePill({
    serverProfiles: SERVERS,
    modelProfiles: MODELS,
  })
  expect(await suggestions(box)).toEqual(['arm', 'coding', 'fast', 'zz-top'])
  expect(
    bff.to('GET', '/api/profiles/server'),
    'server list read once',
  ).toHaveLength(1)
  expect(
    bff.to('GET', '/api/profiles/model'),
    'model list read once',
  ).toHaveLength(1)
})

test('31 B.4: the suggestions are capped at 8, the first eight in order', async () => {
  const many = Array.from({ length: 10 }, (_, i) => `t${i}`)
  const { box } = await instancePill({
    instances: [TAG_ITEM],
    serverProfiles: [{ id: 'big', tags: many, instance: null }],
    modelProfiles: [],
  })
  expect(await suggestions(box)).toEqual(many.slice(0, 8))
})

test('31 B.4: the model profile page suggests from the same union, less the tags of its own form', async () => {
  startAt('#/profiles/model/Qwen3-27B')
  const bff = fakeBff({
    instances: [TAG_ITEM, ITEM_B],
    serverProfiles: SERVERS,
    modelProfiles: MODELS,
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc(
          {},
          { revision: 'r1', enabled: undefined, tags: ['coding', 'fast'] },
        ),
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: 'Qwen3-27B' })
  const group = await within(main).findByRole('group', {
    name: en('model-profile-tags-own'),
  })
  fireEvent.click(
    within(group).getByRole('button', { name: en('instance-tag-add') }),
  )
  const box = await within(group).findByRole('combobox', {
    name: en('instance-tag-new'),
  })
  expect(await suggestions(box)).toEqual(['arm', 'edge', 'gpu', 'v2', 'zz-top'])
  expect(bff.to('GET', '/api/profiles/server')).toHaveLength(1)
  expect(bff.to('GET', '/api/profiles/model')).toHaveLength(1)
})

test('31 B.5: a suggestion read that fails or answers no list brings nothing and says nothing; the other read still suggests', async () => {
  const cases: [string, Partial<BffOptions>, string[]][] = [
    [
      'server 503',
      {
        serverProfiles: () =>
          reply(503, { key: 'client-unavailable', args: [] }),
        modelProfiles: MODELS,
      },
      ['arm', 'coding', 'fast'],
    ],
    [
      'model not JSON',
      {
        serverProfiles: SERVERS,
        modelProfiles: () => reply(500, 'not json'),
      },
      ['arm', 'fast', 'zz-top'],
    ],
    [
      'server answers no list',
      { serverProfiles: () => reply(200, {}), modelProfiles: MODELS },
      ['arm', 'coding', 'fast'],
    ],
    [
      'model network failure',
      {
        serverProfiles: SERVERS,
        modelProfiles: () => Promise.reject(new TypeError('network')),
      },
      ['arm', 'fast', 'zz-top'],
    ],
  ]
  for (const [label, options, expected] of cases) {
    const { main, box } = await instancePill(options)
    expect(await suggestions(box), label).toEqual(expected)
    expect(within(main).queryByRole('alert'), `${label}: no alert`).toBeNull()
    cleanup()
    vi.unstubAllGlobals()
    startAt('#/instances/default')
  }
})

test('31 B.5: the two reads do not wait for each other: the model tags are suggested while the server read is still pending', async () => {
  const h = held()
  const { box } = await instancePill({
    serverProfiles: () => h.answer(),
    modelProfiles: MODELS,
  })
  expect(await suggestions(box)).toEqual(['arm', 'coding', 'fast'])
  h.resolve(reply(200, SERVERS))
  await waitFor(() =>
    expect(shownOptions()).toEqual(['arm', 'coding', 'fast', 'zz-top']),
  )
})
