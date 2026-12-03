// Brief 23 (fe/briefs/23-collapsible-cards.md, K2: 23 K.13 to K.17): the five
// cards of the server profile page (Network, Resources, Advanced, Conversation
// snapshots, SDK tuning) fold as K1's do, with the same Cards group, the
// memory under `pai-cards:server-profile`, and the card of a field opened
// before the focus goes to it. The Used by row, the Delete and its confirm stay
// outside every card. K1's rules (the pattern, the status line, the keyboard)
// are CollapsibleCards1.test.tsx's; this file pins what K2 adds to this page.
// `startAt` forgets the `pai-cards:*` keys before every test.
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
  isHidden,
  reply,
  serverProfileDoc,
  startAt,
} from './test/bff.ts'

const KEY = 'pai-cards:server-profile'
/** The five cards in page order: the id the memory uses, and the title key. */
const CARDS: [string, string][] = [
  ['network', 'server-network'],
  ['resources', 'server-resources'],
  ['advanced', 'server-advanced'],
  ['snapshots', 'server-snapshots'],
  ['sdk', 'server-sdk'],
]
const IDS = CARDS.map(([id]) => id)

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  startAt('')
})

let lastBff: ReturnType<typeof fakeBff>

async function openPage(
  prepare?: () => void,
  options: Parameters<typeof fakeBff>[0] = {},
): Promise<HTMLElement> {
  startAt('#/profiles/server/default')
  prepare?.()
  lastBff = fakeBff({
    serverProfile: () => reply(200, serverProfileDoc()),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 3, name: /Network/ })
  return main
}

type Card = { h3: HTMLElement; toggle: HTMLButtonElement; body: HTMLElement }

function cardOf(titleKey: string): Card {
  const h3 = screen.getAllByRole('heading', { level: 3 }).find((h) => {
    // The title, then the count of changed fields after it (17 U17e.7).
    const text = h.textContent?.trim() ?? ''
    return text === en(titleKey) || text.startsWith(`${en(titleKey)} `)
  })
  expect(h3, `the h3 of ${titleKey}`).toBeDefined()
  const toggle = h3!.querySelector<HTMLButtonElement>('button[aria-expanded]')
  expect(toggle, `${titleKey}: the h3 holds the toggle`).not.toBeNull()
  const body = document.getElementById(toggle!.getAttribute('aria-controls')!)
  expect(body, `${titleKey}: the toggle controls a body`).not.toBeNull()
  return { h3: h3!, toggle: toggle!, body: body! }
}

function isOpen(titleKey: string): boolean {
  const { toggle, body } = cardOf(titleKey)
  const expanded = toggle.getAttribute('aria-expanded') === 'true'
  expect(body.hasAttribute('hidden'), `${titleKey}: hidden agrees`).toBe(
    !expanded,
  )
  return expanded
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function stored(): unknown {
  const raw = localStorage.getItem(KEY)
  return raw === null ? null : JSON.parse(raw)
}

function group(main: HTMLElement): HTMLElement {
  return within(main).getByRole('group', { name: 'Cards' })
}

function controls(main: HTMLElement) {
  return {
    expand: within(group(main)).getByRole('button', { name: 'Expand all' }),
    collapse: within(group(main)).getByRole('button', { name: 'Collapse all' }),
  }
}

// ── 23 K.13: the five cards ─────────────────────────────────────────────────

test('23 K.13: each of the five cards has its toggle in the h3 with aria-expanded and a body div, and all five are open with nothing stored', async () => {
  await openPage()
  for (const [, titleKey] of CARDS) {
    const { h3, toggle, body } = cardOf(titleKey)
    expect(toggle.parentElement, `${titleKey}: in the h3`).toBe(h3)
    expect(body.tagName, `${titleKey}: a div`).toBe('DIV')
    expect(
      toggle.querySelector('svg.icon'),
      `${titleKey}: a chevron`,
    ).not.toBeNull()
    expect(isOpen(titleKey), `${titleKey}: open by default`).toBe(true)
  }
})

test('23 K.13: a toggle stores the closed ids in page order under pai-cards:server-profile, and the page reads them on arrival, ignoring unknown ids', async () => {
  await openPage()
  press(cardOf('server-sdk').toggle)
  press(cardOf('server-network').toggle)
  expect(stored(), 'page order, not click order').toEqual(['network', 'sdk'])
  cleanup()
  await openPage(() =>
    localStorage.setItem(KEY, JSON.stringify(['nope', 'resources', 'sdk'])),
  )
  expect(
    CARDS.filter(([, key]) => !isOpen(key)).map(([id]) => id),
    'the named cards are closed',
  ).toEqual(['resources', 'sdk'])
})

test('23 K.13: a value that is not an array of strings means the defaults', async () => {
  for (const bad of ['not json', '{"a":1}', '[1,2]']) {
    await openPage(() => localStorage.setItem(KEY, bad))
    expect(
      CARDS.filter(([, key]) => !isOpen(key)),
      `${bad}: every card open`,
    ).toEqual([])
    cleanup()
  }
})

// ── 23 K.14: the controls ───────────────────────────────────────────────────

test('23 K.14: the Cards group stands after the Server section’s intro and before Network, and Collapse all and Expand all close and open the five cards, storing them, the focus staying on the button', async () => {
  const main = await openPage()
  const g = group(main)
  const intro = within(main).getByText(en('server-profile-intro'))
  expect(before(intro, g), 'after the intro').toBe(true)
  expect(before(g, cardOf('server-network').h3), 'before Network').toBe(true)
  const { expand, collapse } = controls(main)
  press(collapse)
  expect(
    CARDS.filter(([, key]) => isOpen(key)),
    'all five closed',
  ).toEqual([])
  expect(stored(), 'all five stored').toEqual(IDS)
  expect(document.activeElement).toBe(collapse)
  expect(within(g).getByRole('status').textContent).toBe(
    'Every card is closed.',
  )
  press(expand)
  expect(
    CARDS.filter(([, key]) => !isOpen(key)),
    'all five open',
  ).toEqual([])
  expect(stored()).toEqual([])
  expect(document.activeElement).toBe(expand)
  expect(within(g).getByRole('status').textContent).toBe('Every card is open.')
})

// ── 23 K.15: opened before the focus ────────────────────────────────────────

test('23 K.15: a client check that fails on Save opens the card holding the field in the same commit, then focuses it', async () => {
  const main = await openPage()
  const field = within(main).getByRole('textbox', { name: 'Batch threads' })
  fireEvent.change(field, { target: { value: '33' } })
  press(cardOf('server-resources').toggle)
  expect(isOpen('server-resources'), 'closed with the error in it').toBe(false)
  const { body } = cardOf('server-resources')
  const saw: boolean[] = []
  const real = field.focus.bind(field)
  field.focus = () => {
    saw.push(body.hasAttribute('hidden'))
    real()
  }
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(saw).toEqual([false]))
  expect(isOpen('server-resources'), 'the card is open again').toBe(true)
  expect(document.activeElement).toBe(field)
})

test('23 K.15: a refusal naming a field opens its card before the focus, and one naming no field opens nothing', async () => {
  let answer: () => Response = () =>
    reply(422, {
      key: 'not-whole-number-in-range',
      args: ['ThreadsBatch', '17', '1', '32'],
      field: 'ThreadsBatch',
    })
  const main = await openPage(undefined, {
    serverProfileSave: () => answer(),
  })
  const field = within(main).getByRole('textbox', { name: 'Batch threads' })
  fireEvent.change(field, { target: { value: '17' } })
  press(cardOf('server-resources').toggle)
  const save = within(main).getByRole('button', { name: en('save-button') })
  fireEvent.click(save)
  await waitFor(() => expect(isOpen('server-resources')).toBe(true))
  expect(document.activeElement, 'the focus on the field').toBe(field)
  press(cardOf('server-resources').toggle)
  answer = () => reply(422, { key: 'frobnicated', args: ['x'] })
  fireEvent.click(save)
  await waitFor(() =>
    expect(within(main).queryAllByRole('alert').length).toBeGreaterThan(0),
  )
  expect(isOpen('server-resources'), 'no field, nothing opened').toBe(false)
})

// ── 23 K.16: what stays outside ─────────────────────────────────────────────

test('23 K.16: the Used by row and the Delete stay outside every card and are shown with every card closed', async () => {
  // 28 V2b.3: the names store holds the instance profile's name, the link says it.
  const main = await openPage(undefined, {
    profileNames: {
      server: {},
      instance: { default: 'Main profile' },
      model: {},
    },
  })
  press(controls(main).collapse)
  const used = within(main).getByRole('link', { name: 'Main profile' })
  const del = within(main).getByRole('button', {
    name: en('server-profile-delete'),
  })
  for (const [what, el] of [
    ['the Used by row', used],
    ['the Delete', del],
  ] as const) {
    expect(el.closest('section.card'), `${what}: in no card`).toBeNull()
    expect(isHidden(el), `${what}: shown`).toBe(false)
  }
})

// ── 23 K.12 (K2): the page's storage is its own ─────────────────────────────

test('23 K.13: the memory of this page is not the model profile page’s: a stored layout of the other key changes nothing here', async () => {
  await openPage(() =>
    localStorage.setItem('pai-cards:model-profile', JSON.stringify(['assets'])),
  )
  expect(CARDS.filter(([, key]) => !isOpen(key))).toEqual([])
})

// ── 23 K.11 (K2): a closed card's values are still saved ────────────────────

test('23 K.11: a Save with every card closed sends the edited field and the untouched fields of other closed cards (the server save sends the whole document)', async () => {
  const main = await openPage()
  fireEvent.change(
    within(main).getByRole('textbox', { name: 'Batch threads' }),
    {
      target: { value: '17' },
    },
  )
  press(controls(main).collapse)
  expect(
    CARDS.filter(([, key]) => isOpen(key)),
    'every card is closed',
  ).toEqual([])
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(lastBff.calls.filter((c) => c.method === 'PUT')).toHaveLength(1),
  )
  const put = lastBff.calls.find((c) => c.method === 'PUT')!
  const values = (put.body as { values: Record<string, unknown> }).values
  expect(values.ThreadsBatch, 'the edit, in the Resources card').toBe(17)
  expect(values.LogVerbosity, 'an untouched Advanced field').toBe(3)
  expect(values.OpencodeApiKey, 'an untouched Network field').toBe(
    'sk-local-123',
  )
})
