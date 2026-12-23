// Brief 127 (fe/briefs/127-engine-switching.md), slice GW10b: the instance
// page's "On request" section, GW10.5 to GW10.15 and GW10.25. The whole app
// renders at `#/instances/<id>` against a fake bff on fake timers, as
// Boot.test.tsx, so the list's 5 s poll is driven and nothing waits.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  deferred,
  en,
  fakeBff,
  gatewayRow,
  isHidden,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Fixtures ────────────────────────────────────────────────────────────

function row(over: Partial<Instance> & { id: string }): Instance {
  return {
    engine: 'llama.cpp',
    state: 'inactive',
    bind: 'all',
    dynamicPort: false,
    urls: [],
    group: null,
    startOnRequest: false,
    switching: null,
    ...over,
  }
}

const marked = { startOnRequest: true }
const A = row({ id: 'a1', label: 'Alpha', state: 'active' })
const B = row({ id: 'b2', label: 'Bravo', engine: 'strata' })
const C = row({ id: 'c3', label: null, port: 23621 })
const D = row({ id: 'd4', label: 'Delta' })
const NC = 'llama.cpp :23621'
const ALL = [A, B, C, D]
// Alpha marked: only then can an unsaved box be ticked (GW10.32).
const AM = { ...A, ...marked }
const ON = [AM, B, C, D]

const START = '/api/instances/a1/start-on-request'
const TURNS = '/api/instances/a1/turns'
const startPut = (id: string) => `/api/instances/${id}/start-on-request`

// ── Helpers ─────────────────────────────────────────────────────────────

async function flush() {
  await act(async () => {
    for (let i = 0; i < 20; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

async function poll() {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000)
  })
  await flush()
}

async function open(rows: Instance[] = ALL, options: BffOptions = {}) {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
  startAt('#/instances/a1')
  const bff = fakeBff({ instances: rows, ...options })
  render(<App />)
  await flush()
  const main = screen.getByRole('main')
  return { bff, main }
}

function section(main: HTMLElement): HTMLElement {
  const found = main.querySelector<HTMLElement>('section#on-request')
  expect(found, 'the On request section').not.toBeNull()
  return found!
}

const inside = (main: HTMLElement) => within(section(main))

function startBox(main: HTMLElement): HTMLInputElement {
  const group = inside(main).getByRole('group', {
    name: en('on-request-start-label'),
  })
  return within(group).getByRole('checkbox', {
    name: en('on-request-start-toggle'),
  }) as HTMLInputElement
}

function turnsGroup(main: HTMLElement): HTMLElement {
  return inside(main).getByRole('group', { name: en('on-request-turns-label') })
}

function box(main: HTMLElement, name: string): HTMLInputElement {
  return within(turnsGroup(main)).getByRole('checkbox', {
    name,
  }) as HTMLInputElement
}

function boxes(main: HTMLElement): string[] {
  return within(turnsGroup(main))
    .getAllByRole('checkbox')
    .map((b) => (b as HTMLInputElement).labels?.[0]?.textContent ?? '')
}

function save(main: HTMLElement): HTMLButtonElement {
  return inside(main).getByRole('button', {
    name: en('on-request-turns-save'),
  }) as HTMLButtonElement
}

function offer(main: HTMLElement, names: string): HTMLInputElement {
  return inside(main).getByRole('checkbox', {
    name: en('on-request-turns-also', names),
  }) as HTMLInputElement
}

function anyOffer(main: HTMLElement): HTMLElement | null {
  const start = en('on-request-turns-also', '')
  return inside(main).queryByRole('checkbox', {
    name: (n) => n.startsWith(start.trim()),
  })
}

function effectsList(main: HTMLElement): HTMLElement {
  return inside(main).getByRole('list', {
    name: en('on-request-effects-label'),
  })
}

function effects(main: HTMLElement): string[] {
  return within(effectsList(main))
    .queryAllByRole('listitem')
    .map((li) => li.textContent ?? '')
}

function statuses(main: HTMLElement): HTMLElement[] {
  return inside(main).queryAllByRole('status')
}

function said(main: HTMLElement): string[] {
  return statuses(main)
    .map((s) => s.textContent ?? '')
    .filter((s) => s !== '')
}

function alerts(main: HTMLElement): string[] {
  return inside(main)
    .queryAllByRole('alert')
    .map((a) => a.textContent ?? '')
}

async function press(el: HTMLElement) {
  act(() => el.focus())
  fireEvent.click(el)
  await flush()
}

async function signIn(main: HTMLElement) {
  await press(inside(main).getByRole('button', { name: en('session-sign-in') }))
  const d = screen.getByRole('dialog', { name: en('signin-title') })
  fireEvent.change(
    within(d).getByRole('textbox', { name: en('signin-username') }),
    { target: { value: 'alice' } },
  )
  fireEvent.change(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    { target: { value: 'secret' } },
  )
  await press(within(d).getByRole('button', { name: en('signin-submit') }))
}

const puts = (bff: ReturnType<typeof fakeBff>): string[] =>
  bff.calls.filter((c) => c.method === 'PUT').map((c) => c.path)

const aboutName = (key: string) => `${en('field-about')} ${en(key)}`

const about = (main: HTMLElement, label: string) =>
  inside(main).getByRole('button', { name: aboutName(label) })

/** The lines of a hint, as its paragraphs draw them. */
const lines = (el: HTMLElement) =>
  [...el.querySelectorAll('p')].map((p) => p.textContent)

const reads = (bff: ReturnType<typeof fakeBff>): number =>
  bff.to('GET', '/api/instances').length

const withOf = (body: unknown): string[] =>
  [...(body as { with: string[] }).with].sort()

// ── GW10.5, GW10.6: when the section shows ──────────────────────────────

test('GW10.5: the section sits after Instance profile and before Address', async () => {
  const { main } = await open()
  const h2 = [...main.querySelectorAll('h2')]
  const at = h2.indexOf(section(main).querySelector('h2')!)
  expect(h2[at - 1]!.textContent).toBe(en('instance-profile-title'))
  expect(h2[at + 1]!.textContent).toBe(en('instance-address-title'))
})

test('GW10.27: the title stands alone, with no About and no hint under it', async () => {
  const { main } = await open()
  const h2 = section(main).querySelector('h2')!
  expect(h2.textContent).toBe(en('on-request-title'))
  expect(h2.querySelector('button')).toBeNull()
  expect(
    inside(main).queryByRole('button', {
      name: aboutName('on-request-title'),
    }),
  ).toBeNull()
})

test.each([
  ['pending', () => deferred().promise],
  ['not installed', () => reply(200, { ...gatewayRow(), installed: false })],
])('GW10.5: with the gateway %s there is no section', async (_, navGateway) => {
  const { main } = await open(ALL, { navGateway })
  expect(
    within(main).getByRole('heading', {
      name: en('instance-address-title'),
    }),
  ).toBeTruthy()
  expect(main.querySelector('#on-request')).toBeNull()
  expect(within(main).queryByText(en('on-request-title'))).toBeNull()
})

test.each([
  ['null', { startOnRequest: null }],
  ['absent', { startOnRequest: undefined }],
  ['no boolean', { startOnRequest: 'yes' }],
])(
  'GW10.6: a mark that is %s shows the heading and one paragraph, no control, until the poll reads it',
  async (_, over) => {
    const { bff, main } = await open([{ ...A, ...over }, B])
    expect(section(main).querySelector('h2')!.textContent).toContain(
      en('on-request-title'),
    )
    expect(inside(main).getByText(en('on-request-load-failed'))).toBeTruthy()
    expect(inside(main).queryAllByRole('checkbox')).toEqual([])
    expect(inside(main).queryAllByRole('button'), 'GW10.27').toEqual([])
    expect(
      inside(main).queryByRole('button', {
        name: en('on-request-turns-save'),
      }),
    ).toBeNull()
    bff.setInstances([A, B])
    await poll()
    expect(startBox(main).checked).toBe(false)
    expect(inside(main).queryByText(en('on-request-load-failed'))).toBeNull()
  },
)

// ── GW10.28 to GW10.30: an About on each field ──────────────────────────

test.each([
  ['GW10.28', 'on-request-start-label', 'on-request-start-hint', 'start'],
  ['GW10.29', 'on-request-turns-label', 'on-request-turns-hint', 'turns'],
])(
  '%s: the About in the %s legend shows and hides its text under the field',
  async (_, label, key, field) => {
    const { main } = await open()
    const button = about(main, label)
    expect(button.closest('legend')).not.toBeNull()
    expect(button.getAttribute('aria-expanded')).toBe('false')
    const id = button.getAttribute('aria-controls')!
    expect(id.endsWith(`-request-${field}-hint`), id).toBe(true)
    const hint = document.getElementById(id)!
    expect(isHidden(hint)).toBe(true)
    await press(button)
    expect(button.getAttribute('aria-expanded')).toBe('true')
    expect(isHidden(hint)).toBe(false)
    expect(lines(hint)).toEqual(en(key).split('\n'))
    const group = button.closest('fieldset')!
    expect(group.contains(hint)).toBe(true)
    const above = [
      ...group.querySelectorAll('input[type="checkbox"], [role="status"]'),
    ]
    expect(above.length).toBeGreaterThan(0)
    for (const el of above) {
      expect(
        el.compareDocumentPosition(hint) & Node.DOCUMENT_POSITION_FOLLOWING,
      ).not.toBe(0)
      expect(el.getAttribute('aria-describedby') ?? '').not.toContain(id)
    }
    await press(button)
    expect(button.getAttribute('aria-expanded')).toBe('false')
    expect(isHidden(hint)).toBe(true)
  },
)

test('GW10.29: the two Abouts open apart, change no tick, write nothing and keep focus', async () => {
  const { bff, main } = await open()
  const start = about(main, 'on-request-start-label')
  const turns = about(main, 'on-request-turns-label')
  const ticks = () => [
    startBox(main).checked,
    ...boxes(main).map((n) => box(main, n).checked),
  ]
  const before = ticks()
  await press(start)
  expect(turns.getAttribute('aria-expanded')).toBe('false')
  expect(document.activeElement).toBe(start)
  await press(turns)
  expect(start.getAttribute('aria-expanded')).toBe('true')
  expect(document.activeElement).toBe(turns)
  await press(start)
  expect(turns.getAttribute('aria-expanded')).toBe('true')
  expect(ticks()).toEqual(before)
  expect(puts(bff)).toEqual([])
})

// ── GW10.7: Start on request ────────────────────────────────────────────

test('GW10.7: a change writes at once, one write at a time, and the status says what requests now do', async () => {
  const gate = deferred()
  const { bff, main } = await open(ALL, {
    startOnRequest: (_, __, n) =>
      n === 1 ? gate.promise : reply(200, { enabled: false }),
  })
  const before = statuses(main)
  expect(said(main)).toEqual([])
  await press(startBox(main))
  await press(startBox(main))
  expect(bff.to('PUT', START).map((c) => c.body)).toEqual([{ enabled: true }])
  expect(startBox(main).getAttribute('aria-disabled')).toBe('true')
  bff.setInstances([{ ...A, ...marked }, B, C, D])
  gate.resolve(reply(200, { enabled: true }))
  await flush()
  expect(startBox(main).checked).toBe(true)
  expect(said(main)).toEqual([en('on-request-start-on')])
  expect(before, 'the region was there before the write').toContain(
    statuses(main).find((s) => s.textContent !== ''),
  )
  bff.setInstances(ALL)
  await press(startBox(main))
  expect(startBox(main).checked).toBe(false)
  expect(said(main)).toEqual([en('on-request-start-off')])
})

test.each([
  [
    'a 503',
    () => reply(503, { key: 'client-unavailable' }),
    'api-client-unavailable',
  ],
  ['a 504', () => reply(504, { key: 'client-timeout' }), 'write-timeout'],
  [
    'a re-key',
    () => reply(409, { key: 'instance-rekeying' }),
    'request-failed',
  ],
  [
    'a network failure',
    () => Promise.reject(new TypeError('down')),
    'request-failed',
  ],
])(
  'GW10.7: %s is an alert, and the box shows the mark read again',
  async (_, write, key) => {
    const { bff, main } = await open(ALL, {
      startOnRequest: () => {
        // The write may have landed: the next read says so.
        bff.setInstances([{ ...A, ...marked }, B, C, D])
        return write()
      },
    })
    const n = reads(bff)
    await press(startBox(main))
    expect(alerts(main)).toEqual([en(key)])
    expect(reads(bff)).toBeGreaterThan(n)
    expect(startBox(main).checked).toBe(true)
    expect(said(main)).toEqual([])
  },
)

test('GW10.7: when the second read fails too the box shows the previous value', async () => {
  const { bff, main } = await open(ALL, {
    startOnRequest: () => {
      bff.setInstances(() => reply(500))
      return reply(500)
    },
  })
  await press(startBox(main))
  expect(alerts(main)).toEqual([en('request-failed')])
  expect(startBox(main).checked).toBe(false)
})

test('GW10.7: a 401 offers Sign in, and the focus goes back to the box', async () => {
  const { main } = await open(ALL, {
    startOnRequest: () => reply(401, { key: 'session-required' }),
  })
  await press(startBox(main))
  expect(alerts(main)).toEqual([en('session-ended-retry')])
  await signIn(main)
  expect(alerts(main)).toEqual([])
  expect(document.activeElement).toBe(startBox(main))
})

// ── GW10.8, GW10.9: Takes turns with ────────────────────────────────────

test('GW10.8: one box per other instance in list order, ticked for the alternatives, saying who already takes turns elsewhere', async () => {
  const { main } = await open([
    { ...AM, group: 'g1' },
    { ...B, group: 'g1' },
    { ...C, group: 'g2' },
    { ...D, group: 'g2' },
  ])
  expect(boxes(main)).toEqual(['Bravo', NC, 'Delta'])
  expect(boxes(main).map((n) => box(main, n).checked)).toEqual([
    true,
    false,
    false,
  ])
  const described = (name: string) =>
    (box(main, name).getAttribute('aria-describedby') ?? '')
      .split(' ')
      .filter((i) => i !== '')
      .map((i) => document.getElementById(i)?.textContent)
  expect(described('Bravo'), 'its only alternative is this group').toEqual([])
  expect(described(NC)).toEqual([en('on-request-turns-already', 'Delta')])
  expect(described('Delta')).toEqual([en('on-request-turns-already', NC)])
})

test('GW10.9: with no other instance, a sentence in place of the boxes and Save turns', async () => {
  const { main } = await open([A])
  expect(inside(main).getByText(en('on-request-turns-alone'))).toBeTruthy()
  expect(inside(main).getAllByRole('checkbox')).toEqual([startBox(main)])
  expect(inside(main).queryByText(en('on-request-turns-need-start'))).toBeNull()
  expect(about(main, 'on-request-turns-label'), 'GW10.29').toBeTruthy()
  expect(
    inside(main).queryByRole('button', { name: en('on-request-turns-save') }),
  ).toBeNull()
})

// ── GW10.32 to GW10.34: ticking needs Start on request ──────────────────

const needStart = (main: HTMLElement) =>
  inside(main).queryByText(en('on-request-turns-need-start'))

const off = (el: HTMLElement) => el.getAttribute('aria-disabled') === 'true'

const G = { group: 'g1' }

test('GW10.32: with the mark off only a saved box can be ticked, and one line says why', async () => {
  const { bff, main } = await open([
    { ...A, ...G },
    { ...B, ...G },
    { ...C, group: 'g2' },
    { ...D, group: 'g2' },
  ])
  const line = needStart(main)!
  expect(line).not.toBeNull()
  expect(line.matches('p.field-hint#on-request-turns-need-start')).toBe(true)
  expect(
    line.closest('[aria-live], [role="status"], [role="alert"]'),
  ).toBeNull()
  expect(
    line.compareDocumentPosition(box(main, 'Bravo')) &
      Node.DOCUMENT_POSITION_FOLLOWING,
  ).not.toBe(0)
  expect(off(box(main, 'Bravo'))).toBe(false)
  expect(box(main, 'Bravo').getAttribute('aria-describedby') ?? '').toBe('')
  const inactive = box(main, NC)
  expect(off(inactive)).toBe(true)
  expect(inactive.disabled, 'still a Tab stop').toBe(false)
  const ids = inactive.getAttribute('aria-describedby')!.split(' ')
  expect(ids.map((i) => document.getElementById(i)?.textContent)).toEqual([
    en('on-request-turns-already', 'Delta'),
    en('on-request-turns-need-start'),
  ])
  await press(inactive)
  expect(box(main, NC).checked).toBe(false)
  expect(save(main).getAttribute('aria-disabled')).toBe('true')
  expect(anyOffer(main), 'never for this one').toBeNull()
  await press(box(main, 'Bravo'))
  expect(box(main, 'Bravo').checked).toBe(false)
  expect(off(box(main, 'Bravo')), 'saved: it can be ticked again').toBe(false)
  await press(box(main, 'Bravo'))
  expect(box(main, 'Bravo').checked).toBe(true)
  expect(puts(bff)).toEqual([])
})

test('GW10.32: no line when every other instance is in the saved set', async () => {
  const { main } = await open([
    { ...A, ...G },
    { ...B, ...G },
  ])
  expect(turnsGroup(main)).toBeTruthy()
  expect(needStart(main)).toBeNull()
})

test('GW10.33: the boxes follow the answer of the write, not the click, before the list is read', async () => {
  const gate = deferred()
  const { bff, main } = await open(ALL, {
    startOnRequest: () => gate.promise,
  })
  await press(startBox(main))
  expect(needStart(main), 'not answered yet').not.toBeNull()
  expect(off(box(main, 'Bravo'))).toBe(true)
  bff.setInstances(() => reply(500))
  gate.resolve(reply(200, { enabled: true }))
  await flush()
  expect(needStart(main)).toBeNull()
  expect(off(box(main, 'Bravo'))).toBe(false)
})

test('GW10.33: a failed write leaves the boxes as they were', async () => {
  const { main } = await open(ALL, { startOnRequest: () => reply(500) })
  await press(startBox(main))
  expect(needStart(main)).not.toBeNull()
  expect(off(box(main, 'Bravo'))).toBe(true)
})

test.each(['here', 'elsewhere'])(
  'GW10.33: turned off %s, unsaved new ticks and the offer go, an unsaved untick stays, no turns are written',
  async (where) => {
    const rows = [{ ...AM, ...G }, { ...B, ...G }, C, D]
    const { bff, main } = await open(rows, {
      startOnRequest: () => {
        bff.setInstances([{ ...A, ...G }, { ...B, ...G }, C, D])
        return reply(200, { enabled: false })
      },
    })
    await press(box(main, 'Bravo'))
    await press(box(main, NC))
    await press(offer(main, NC))
    if (where === 'here') {
      await press(startBox(main))
      expect(document.activeElement).toBe(startBox(main))
    } else {
      bff.setInstances([{ ...A, ...G }, { ...B, ...G }, C, D])
      await poll()
    }
    expect(box(main, 'Bravo').checked).toBe(false)
    expect(box(main, NC).checked).toBe(false)
    expect(anyOffer(main)).toBeNull()
    expect(bff.to('PUT', TURNS)).toEqual([])
    bff.setInstances(rows)
    await poll()
    expect(box(main, NC).checked, 'gone, not only hidden').toBe(false)
  },
)

test('GW10.34: with the mark off the saved ticks can be taken off and saved, and are then inactive', async () => {
  const { bff, main } = await open([{ ...A, ...G }, { ...B, ...G }, C])
  await press(box(main, 'Bravo'))
  bff.setInstances([A, B, C])
  await press(save(main))
  expect(puts(bff)).toEqual([TURNS])
  expect(bff.to('PUT', TURNS)[0]!.body).toEqual({ with: [] })
  expect(said(main)).toEqual([en('on-request-turns-none')])
  expect(off(box(main, 'Bravo'))).toBe(true)
  expect(needStart(main)).not.toBeNull()
  expect(document.activeElement).toBe(save(main))
})

// ── GW10.10: what requests do ───────────────────────────────────────────

type Case = {
  name: string
  rows: Instance[]
  click: string[]
  items: () => string[]
}

const stops = (names: string) => [
  en('on-request-effect-stops-others', names),
  en('on-request-effect-stops-this', names),
]
const waits = () => [en('on-request-effect-wait')]

const CASES: Case[] = [
  {
    name: 'unmarked, nothing ticked',
    rows: ALL,
    click: [],
    items: () => [en('on-request-effect-never')],
  },
  {
    name: 'unmarked, a marked and an unmarked one ticked',
    rows: [
      { ...A, group: 'g1' },
      { ...B, ...marked, group: 'g1' },
      { ...C, group: 'g1' },
      D,
    ],
    click: [],
    items: () => [
      en('on-request-effect-never'),
      en('on-request-effect-blocks', 'Bravo'),
      en('on-request-effect-unmarked', NC),
    ],
  },
  {
    name: 'marked, nothing ticked',
    rows: [{ ...A, ...marked }, B, C, D],
    click: [],
    items: () => [en('on-request-effect-starts')],
  },
  {
    name: 'marked, only an unmarked one ticked',
    rows: [{ ...A, ...marked }, B, C, D],
    click: [NC],
    items: () => [
      en('on-request-effect-starts'),
      en('on-request-effect-unmarked', NC),
      en('on-request-effect-blocked'),
    ],
  },
  {
    name: 'marked, two marked and one unmarked ticked, names in list order',
    rows: [{ ...A, ...marked }, { ...B, ...marked }, { ...C, ...marked }, D],
    click: ['Delta', NC, 'Bravo'],
    items: () => [
      ...stops(`Bravo, ${NC}`),
      en('on-request-effect-unmarked', 'Delta'),
      en('on-request-effect-blocked'),
      ...waits(),
    ],
  },
  {
    name: 'all saved alternatives unticked',
    rows: [
      { ...A, group: 'g1' },
      { ...B, group: 'g1' },
      { ...C, group: 'g1' },
      D,
    ],
    click: ['Bravo', NC],
    items: () => [
      en('on-request-effect-never'),
      en('on-request-effect-rest', `Bravo, ${NC}`),
    ],
  },
  {
    name: 'the one saved alternative unticked',
    rows: [
      { ...A, group: 'g1' },
      { ...B, group: 'g1' },
    ],
    click: ['Bravo'],
    items: () => [en('on-request-effect-never')],
  },
  {
    name: 'a ticked one leaves others behind',
    rows: [AM, B, { ...C, group: 'g2' }, { ...D, group: 'g2' }],
    click: [NC],
    items: () => [
      en('on-request-effect-starts'),
      en('on-request-effect-unmarked', NC),
      en('on-request-effect-blocked'),
      en('on-request-effect-moves', NC, 'Delta'),
    ],
  },
]

test.each(CASES)(
  'GW10.10: what requests do, $name',
  async ({ rows, click, items }) => {
    const { bff, main } = await open(rows)
    for (const name of click) await press(box(main, name))
    expect(effects(main)).toEqual(items())
    expect(puts(bff), 'computed from the ticks, nothing written').toEqual([])
  },
)

test('GW10.10: the unmarked names are instance links, and the list is heard with Save turns, before it, not live', async () => {
  const { main } = await open(ON)
  await press(box(main, 'Bravo'))
  await press(box(main, NC))
  const list = effectsList(main)
  expect(
    within(list)
      .getAllByRole('link')
      .map((a) => [a.textContent, a.getAttribute('href')]),
  ).toEqual([
    ['Bravo', '#/instances/b2'],
    [NC, '#/instances/c3'],
  ])
  expect(list.getAttribute('role')).toBe('list')
  expect(
    list.closest('[aria-live], [role="status"], [role="alert"]'),
  ).toBeNull()
  expect(save(main).getAttribute('aria-describedby')?.split(' ')).toContain(
    list.id,
  )
  expect(
    list.compareDocumentPosition(save(main)) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).not.toBe(0)
})

// ── GW10.25: the offer ──────────────────────────────────────────────────

test('GW10.25: the offer names the unmarked ones, is not ticked, counts as given while ticked, and is forgotten when it goes', async () => {
  const { main } = await open([AM, B, { ...C, ...marked }, D])
  expect(anyOffer(main), 'nothing ticked').toBeNull()
  await press(box(main, 'Bravo'))
  const o = offer(main, 'Bravo')
  expect(o.checked).toBe(false)
  expect(
    effectsList(main).compareDocumentPosition(o) &
      Node.DOCUMENT_POSITION_FOLLOWING,
  ).not.toBe(0)
  expect(
    o.compareDocumentPosition(save(main)) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).not.toBe(0)
  await press(o)
  expect(effects(main)).toEqual([...stops('Bravo'), ...waits()])
  await press(box(main, 'Bravo'))
  expect(anyOffer(main), 'nothing ticked again').toBeNull()
  await press(box(main, 'Bravo'))
  expect(offer(main, 'Bravo').checked).toBe(false)
})

test('GW10.25: no offer when this one and every ticked one are marked', async () => {
  const { main } = await open([
    { ...A, ...marked },
    { ...B, ...marked },
  ])
  await press(box(main, 'Bravo'))
  expect(anyOffer(main)).toBeNull()
})

test('GW10.25: Save turns writes the set, then after its 204 each mark, one after the other in list order', async () => {
  const set = deferred()
  const first = deferred()
  const { bff, main } = await open(ON, {
    turns: () => set.promise,
    startOnRequest: (_, id) =>
      id === 'b2' ? first.promise : reply(200, { enabled: true }),
  })
  await press(box(main, NC))
  await press(box(main, 'Bravo'))
  await press(offer(main, `Bravo, ${NC}`))
  await press(save(main))
  expect(puts(bff)).toEqual([TURNS])
  expect(withOf(bff.to('PUT', TURNS)[0]!.body)).toEqual(['b2', 'c3'])
  set.resolve(reply(204))
  await flush()
  expect(puts(bff)).toEqual([TURNS, startPut('b2')])
  bff.setInstances([
    ...[A, B, C].map((r) => ({ ...r, ...marked, group: 'g1' })),
    D,
  ])
  first.resolve(reply(200, { enabled: true }))
  await flush()
  expect(puts(bff)).toEqual([TURNS, startPut('b2'), startPut('c3')])
  expect(bff.to('PUT', startPut('c3'))[0]!.body).toEqual({ enabled: true })
  expect(said(main)).toEqual([
    en('on-request-turns-saved-marked', `Bravo, ${NC}`),
  ])
})

test('GW10.25: a mark that fails stops the rest, names those left, and Save turns retries only them', async () => {
  const { bff, main } = await open(ON, {
    startOnRequest: (_, id) => {
      // The first mark lands, and the next read says so.
      bff.setInstances([
        { ...AM, group: 'g1' },
        { ...B, ...marked, group: 'g1' },
        { ...C, group: 'g1' },
        { ...D, group: 'g1' },
      ])
      return id === 'c3'
        ? reply(503, { key: 'client-unavailable' })
        : reply(200, { enabled: true })
    },
  })
  await press(box(main, 'Bravo'))
  await press(box(main, NC))
  await press(box(main, 'Delta'))
  await press(offer(main, `Bravo, ${NC}, Delta`))
  const n = reads(bff)
  await press(save(main))
  expect(puts(bff)).toEqual([TURNS, startPut('b2'), startPut('c3')])
  expect(alerts(main)).toEqual([
    en('on-request-turns-also-failed', `${NC}, Delta`),
  ])
  expect(reads(bff)).toBeGreaterThan(n)
  expect(said(main)).toEqual([])
})

test('GW10.25: after a failed mark the box stays ticked and a second Save turns sends the marks left, not the set', async () => {
  let fail = true
  const saved = [
    { ...AM, group: 'g1' },
    { ...B, ...marked, group: 'g1' },
    { ...C, group: 'g1' },
    { ...D, group: 'g1' },
  ]
  const { bff, main } = await open(ON, {
    turns: () => reply(204),
    startOnRequest: (_, id) => {
      // From the first write on, the reads answer the set as saved.
      bff.setInstances(saved)
      return id === 'c3' && fail
        ? reply(503, { key: 'client-unavailable' })
        : reply(200, { enabled: true })
    },
  })
  await press(box(main, 'Bravo'))
  await press(box(main, NC))
  await press(box(main, 'Delta'))
  await press(offer(main, `Bravo, ${NC}, Delta`))
  await press(save(main))
  expect(offer(main, `${NC}, Delta`).checked).toBe(true)
  expect(save(main).getAttribute('aria-disabled')).not.toBe('true')
  fail = false
  const before = puts(bff).length
  await press(save(main))
  expect(puts(bff).slice(before)).toEqual([startPut('c3'), startPut('d4')])
  expect(alerts(main)).toEqual([])
})

test('GW10.25: a poll that answers the old rows between the writes does not untick the offer', async () => {
  const first = deferred()
  const { bff, main } = await open(ON, {
    startOnRequest: () => first.promise,
  })
  await press(box(main, 'Bravo'))
  await press(offer(main, 'Bravo'))
  await press(save(main))
  expect(puts(bff)).toEqual([TURNS, startPut('b2')])
  // Sent before the save: the set is not in it yet.
  await poll()
  bff.setInstances([{ ...AM, group: 'g1' }, { ...B, group: 'g1' }, C, D])
  first.resolve(reply(503, { key: 'client-unavailable' }))
  await flush()
  expect(offer(main, 'Bravo').checked).toBe(true)
  expect(save(main).getAttribute('aria-disabled')).not.toBe('true')
})

test('GW10.25: a 401 on a mark is the session alert with Sign in', async () => {
  const { main } = await open(ON, {
    startOnRequest: () => reply(401, { key: 'session-required' }),
  })
  await press(box(main, 'Bravo'))
  await press(offer(main, 'Bravo'))
  await press(save(main))
  expect(alerts(main)).toEqual([en('session-ended-retry')])
  expect(
    inside(main).getByRole('button', { name: en('session-sign-in') }),
  ).toBeTruthy()
})

// ── GW10.11: Save turns ─────────────────────────────────────────────────

test('GW10.11: Save turns is off until the ticks differ, writes once with no question, keeps the focus and reads again', async () => {
  const gate = deferred()
  const { bff, main } = await open(ON, { turns: () => gate.promise })
  const off = () => save(main).getAttribute('aria-disabled') === 'true'
  expect(off()).toBe(true)
  expect(save(main).disabled, 'it stays focusable').toBe(false)
  await press(save(main))
  expect(puts(bff)).toEqual([])
  await press(box(main, 'Bravo'))
  expect(off()).toBe(false)
  const n = reads(bff)
  await press(save(main))
  await press(save(main))
  expect(off(), 'a write is open').toBe(true)
  expect(puts(bff)).toEqual([TURNS])
  expect(bff.to('PUT', TURNS)[0]!.body).toEqual({ with: ['b2'] })
  expect(screen.queryByRole('dialog')).toBeNull()
  bff.setInstances([{ ...AM, group: 'g1' }, { ...B, group: 'g1' }, C, D])
  gate.resolve(reply(204))
  await flush()
  expect(said(main)).toEqual([en('on-request-turns-saved', 'Bravo')])
  expect(reads(bff)).toBeGreaterThan(n)
  expect(document.activeElement).toBe(save(main))
  expect(off(), 'the ticks are the saved set').toBe(true)
})

test('GW10.11: saving no tick sends an empty set and says so', async () => {
  const { bff, main } = await open([
    { ...A, group: 'g1' },
    { ...B, group: 'g1' },
  ])
  await press(box(main, 'Bravo'))
  bff.setInstances([A, B])
  await press(save(main))
  expect(bff.to('PUT', TURNS).map((c) => c.body)).toEqual([{ with: [] }])
  expect(said(main)).toEqual([en('on-request-turns-none')])
})

// ── GW10.12: unsaved ticks and the poll ─────────────────────────────────

function asksBrowser(): boolean {
  const e = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(e)
  return e.defaultPrevented
}

test('GW10.12: an edited tick, or a ticked offer, is an unsaved change the page asks about', async () => {
  const { main } = await open([
    { ...AM, group: 'g1' },
    { ...B, group: 'g1' },
  ])
  expect(asksBrowser()).toBe(false)
  await press(box(main, 'Bravo'))
  expect(asksBrowser(), 'unticked').toBe(true)
  await press(box(main, 'Bravo'))
  expect(asksBrowser(), 'back').toBe(false)
  await press(offer(main, 'Bravo'))
  expect(asksBrowser(), 'the offer').toBe(true)
  await press(
    within(screen.getByRole('navigation', { name: en('nav-label') })).getByRole(
      'link',
      { name: en('nav-overview') },
    ),
  )
  expect(screen.getByRole('dialog', { name: en('discard-title') })).toBeTruthy()
})

test('GW10.12: the poll moves ticks nobody edited, keeps edited ones, and drops the box of a gone instance', async () => {
  const { bff, main } = await open(ON)
  bff.setInstances([{ ...AM, group: 'g1' }, B, { ...C, group: 'g1' }, D])
  await poll()
  expect(box(main, NC).checked, 'follows the poll').toBe(true)
  await press(box(main, 'Bravo'))
  bff.setInstances(ON)
  await poll()
  expect(box(main, 'Bravo').checked, 'edited, kept').toBe(true)
  expect(box(main, NC).checked, 'edited set, kept').toBe(true)
  bff.setInstances([AM, C, D])
  await poll()
  expect(boxes(main)).toEqual([NC, 'Delta'])
})

// ── GW10.13: Save turns refused ─────────────────────────────────────────

test.each([
  [
    'two of them start at boot',
    () => reply(409, { key: 'exclusive-group-boot', args: ['Bravo', 'g1'] }),
    () => en('on-request-turns-boot', 'Bravo'),
  ],
  [
    'one is gone',
    () => reply(404, { key: 'client-no-instance' }),
    () => en('on-request-turns-gone'),
  ],
  [
    'a re-key',
    () => reply(409, { key: 'instance-rekeying' }),
    () => en('request-failed'),
  ],
  [
    'the manager is away',
    () => reply(503, { key: 'client-unavailable' }),
    () => en('api-client-unavailable'),
  ],
  [
    'the network fails',
    () => Promise.reject(new TypeError('down')),
    () => en('request-failed'),
  ],
])(
  'GW10.13: when %s the alert says it, the ticks stay, the instances are read again and no mark is sent',
  async (_, turns, text) => {
    const { bff, main } = await open(ON, { turns })
    await press(box(main, 'Bravo'))
    await press(offer(main, 'Bravo'))
    const n = reads(bff)
    await press(save(main))
    expect(alerts(main)).toEqual([text()])
    expect(said(main)).toEqual([])
    expect(box(main, 'Bravo').checked).toBe(true)
    expect(offer(main, 'Bravo').checked).toBe(true)
    expect(reads(bff)).toBeGreaterThan(n)
    expect(puts(bff)).toEqual([TURNS])
  },
)

test('GW10.13: a 401 offers Sign in, and the focus goes back to Save turns', async () => {
  const { main } = await open(ON, {
    turns: () => reply(401, { key: 'session-required' }),
  })
  await press(box(main, 'Bravo'))
  await press(save(main))
  expect(alerts(main)).toEqual([en('session-ended-retry')])
  await signIn(main)
  expect(alerts(main)).toEqual([])
  expect(box(main, 'Bravo').checked).toBe(true)
  expect(document.activeElement).toBe(save(main))
})

// ── Review of GW10b ─────────────────────────────────────────────────────

test.each([
  ['status', [A, B], () => reply(200, { enabled: true }), [AM, B]],
  ['alert', [AM, B], () => reply(503, { key: 'client-unavailable' }), [AM, B]],
])(
  'GW10.25: saving the turns clears the start box’s own %s (10b review D1)',
  async (_, rows, write, after) => {
    const { bff, main } = await open(rows, {
      startOnRequest: (_, id, n) => {
        if (n > 1 || id !== 'a1') return reply(200, { enabled: true })
        bff.setInstances(after)
        return write()
      },
    })
    await press(startBox(main))
    const own = [...said(main), ...alerts(main)]
    expect(own, 'the box said something').toHaveLength(1)
    await press(box(main, 'Bravo'))
    await press(offer(main, 'Bravo'))
    bff.setInstances([
      { ...AM, group: 'g1' },
      { ...B, ...marked, group: 'g1' },
    ])
    await press(save(main))
    expect(startBox(main).checked).toBe(true)
    expect(said(main)).toEqual([en('on-request-turns-saved-marked', 'Bravo')])
    expect(alerts(main)).toEqual([])
  },
)

test('GW10.25: each mark’s answer shows at once, and stays when the second read fails (10b review D2)', async () => {
  const second = deferred()
  const { bff, main } = await open([AM, B, C], {
    startOnRequest: (_, id) =>
      id === 'b2' ? reply(200, { enabled: true }) : second.promise,
  })
  await press(box(main, 'Bravo'))
  await press(box(main, NC))
  await press(offer(main, `Bravo, ${NC}`))
  bff.setInstances(() => reply(500))
  await press(save(main))
  expect(offer(main, NC).checked, 'while the next write is open').toBe(true)
  second.resolve(reply(200, { enabled: true }))
  await flush()
  expect(box(main, 'Bravo').checked).toBe(true)
  expect(anyOffer(main), 'no mark is left to offer').toBeNull()
  expect(asksBrowser(), 'nothing is unsaved').toBe(false)
})

test('GW10.25: a mark that answered is not offered again when the next fails and so does the read (10b review D2)', async () => {
  const { bff, main } = await open([AM, B, C], {
    startOnRequest: (_, id) =>
      id === 'b2'
        ? reply(200, { enabled: true })
        : reply(503, { key: 'client-unavailable' }),
  })
  await press(box(main, 'Bravo'))
  await press(box(main, NC))
  await press(offer(main, `Bravo, ${NC}`))
  bff.setInstances(() => reply(500))
  await press(save(main))
  expect(alerts(main)).toEqual([en('on-request-turns-also-failed', NC)])
  expect(offer(main, NC).checked).toBe(true)
})

test('GW10.10: a ticked instance whose mark is not read is not said to leave the others running (10b review D3)', async () => {
  const { main } = await open([
    { ...A, ...marked },
    { ...B, startOnRequest: null },
    C,
  ])
  await press(box(main, 'Bravo'))
  expect(effects(main)).toEqual([])
  await press(box(main, NC))
  expect(effects(main)).toEqual([
    en('on-request-effect-unmarked', NC),
    en('on-request-effect-blocked'),
  ])
})

test('GW10.25: nor are requests said to start each of them (10b review D3)', async () => {
  const { bff, main } = await open([AM, { ...B, startOnRequest: null }, C])
  await press(box(main, 'Bravo'))
  await press(box(main, NC))
  await press(offer(main, NC))
  bff.setInstances([
    { ...AM, group: 'g1' },
    { ...B, startOnRequest: null, group: 'g1' },
    { ...C, ...marked, group: 'g1' },
  ])
  await press(save(main))
  expect(said(main)).toEqual([en('on-request-turns-saved', `Bravo, ${NC}`)])
})

// ── GW10.15: the keyboard ───────────────────────────────────────────────

test('GW10.15, GW10.30: Tab goes each About before its own controls, the unmarked links, the offer, Save turns', async () => {
  const { main } = await open(ON)
  await press(box(main, 'Bravo'))
  const stops = [
    ...section(main).querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1' &&
      !isHidden(el),
  )
  expect(stops).toEqual([
    about(main, 'on-request-start-label'),
    startBox(main),
    about(main, 'on-request-turns-label'),
    box(main, 'Bravo'),
    box(main, NC),
    box(main, 'Delta'),
    within(effectsList(main)).getByRole('link', { name: 'Bravo' }),
    offer(main, 'Bravo'),
    save(main),
  ])
})
