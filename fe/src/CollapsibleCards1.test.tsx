// Brief 23 (fe/briefs/23-collapsible-cards.md, K1: 23 K.1 to K.12 and K.18):
// the cards of the model profile page (Assets and 7) and of the instance
// profile's entry page (8) fold behind a toggle in their h3, with Expand all
// and Collapse all above them and the last layout remembered per page kind.
// The two pages are driven by one table of their differences, so each rule is
// pinned on both. `startAt` forgets the `pai-cards:*` keys before every test.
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
import { instanceProfileModelHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  DEVICES,
  before,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  isHidden,
  modelProfileDoc,
  reply,
  serverDoc,
  startAt,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const MODEL = 'Qwen3-27B'
const PROFILE = 'office'
const SERVER = 'office-server'

type Kind = {
  label: string
  hash: string
  /** The cards' ids in page order: the order of the stored array. */
  ids: string[]
  storage: string
  /** The cards open on a first arrival. */
  closedByDefault: string[]
  /** `prepare` runs after the route is set and before the page renders (the
   * arrival's own `startAt` forgets the cards' keys). */
  open: (prepare?: () => void) => Promise<HTMLElement>
  /** The jump list's id prefix. */
  jumpId: string
  /** Whether some card of the page carries an About beside its title. */
  hasAbout: boolean
}

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  startAt('')
})

// ── The two pages ───────────────────────────────────────────────────────────

async function openModelPage(prepare?: () => void): Promise<HTMLElement> {
  startAt(`#/profiles/model/${MODEL}`)
  prepare?.()
  lastBff = fakeBff({
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { model: '/m/Qwen3-27B.gguf', 'top-k': '20', 'cache-reuse': '256' },
          { revision: 'r1' },
        ),
      ),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await waitFor(() =>
    expect(document.getElementById('model-profile-card-assets')).not.toBeNull(),
  )
  return main
}

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [MODEL], usedBy: ['default'] },
]
const SERVERS: ServerProfile[] = [
  { id: SERVER, tags: [], port: 8081 },
  { id: 'default', tags: [], port: 8080 },
]
const MODELS: ModelProfile[] = [
  {
    id: MODEL,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]

const entryOverride: Record<string, string | null> = {}

/** The fake of the page the last `open*` mounted. */
let lastBff: ReturnType<typeof fakeBff>

async function openEntryPage(prepare?: () => void): Promise<HTMLElement> {
  startAt(instanceProfileModelHref(PROFILE, MODEL))
  prepare?.()
  const values = {
    device: 'CUDA0,ROCm0',
    'tensor-split': '3/1',
    ...entryOverride,
  }
  lastBff = fakeBff({
    devices: DEVICES,
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: MODEL, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(values, {
          profile: PROFILE,
          server: SERVER,
        }),
      ),
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { 'spec-type': 'draft-mtp', mmproj: '/m/mmproj.gguf' },
          { enabled: undefined, usedBy: [PROFILE] },
        ),
      ),
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    serverProfiles: SERVERS,
    modelProfiles: MODELS,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await waitFor(() =>
    expect(document.getElementById('model-profile-card-gpu')).not.toBeNull(),
  )
  return main
}

const KINDS: Kind[] = [
  {
    label: 'model profile page',
    hash: `#/profiles/model/${MODEL}`,
    ids: [
      'tags',
      'sampling',
      'assets',
      'embeddings',
      'kv-cache',
      'chat-reasoning',
      'advanced',
      'vision',
      'speculative-decoding',
    ],
    storage: 'pai-cards:model-profile',
    closedByDefault: ['assets'],
    open: openModelPage,
    jumpId: 'model-profile-jump-list',
    hasAbout: false,
  },
  {
    label: 'entry page',
    hash: instanceProfileModelHref(PROFILE, MODEL),
    // 86.21: the Common card is first on the entry page.
    ids: [
      'common',
      'gpu',
      'tensor',
      'hardware',
      'resource-context',
      'kv-cache',
      'advanced',
      'vision',
      'speculative-decoding',
    ],
    storage: 'pai-cards:instance-profile-entry',
    closedByDefault: [],
    open: openEntryPage,
    jumpId: 'instance-profile-entry-jump-list',
    hasAbout: true,
  },
]

// ── Helpers ─────────────────────────────────────────────────────────────────

type Card = { h3: HTMLElement; toggle: HTMLButtonElement; body: HTMLElement }

function cardOf(id: string): Card {
  const h3 = document.getElementById(`model-profile-card-${id}`)
  expect(h3, `the h3 of ${id}`).not.toBeNull()
  const toggle = h3!.querySelector<HTMLButtonElement>('button[aria-expanded]')
  expect(toggle, `${id}: the h3 holds the toggle`).not.toBeNull()
  const body = document.getElementById(toggle!.getAttribute('aria-controls')!)
  expect(body, `${id}: the toggle controls a body`).not.toBeNull()
  return { h3: h3 as HTMLElement, toggle: toggle!, body: body! }
}

function isOpen(id: string): boolean {
  const { toggle, body } = cardOf(id)
  const expanded = toggle.getAttribute('aria-expanded') === 'true'
  expect(
    body.hasAttribute('hidden'),
    `${id}: hidden and aria-expanded agree`,
  ).toBe(!expanded)
  return expanded
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function stored(k: Kind): unknown {
  const raw = localStorage.getItem(k.storage)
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

function tabbable(root: HTMLElement): HTMLElement[] {
  return [
    ...root.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1' &&
      !isHidden(el),
  )
}

function jumpEntries(main: HTMLElement, listId: string): HTMLElement[] {
  const list = main.querySelector<HTMLElement>(`#${listId}`)
  expect(list, 'the jump list').not.toBeNull()
  return within(list!).getAllByRole('button')
}

const CHEVRON = 'm6 9 6 6 6-6'

/** The third card that is open on a first arrival (Assets is closed, and with
 * brief 121 it is the model page's third card). */
function openCard(k: Kind): string {
  return k.ids.filter((id) => !k.closedByDefault.includes(id))[2]!
}

for (const k of KINDS) {
  // ── 23 K.1: the card ─────────────────────────────────────────────────────

  test(`23 K.1, ${k.label}: each card's h3 holds a button with aria-expanded and aria-controls, its title, then an aria-hidden chevron-down, and the card's About follows that button inside the h3 and never inside it; the body is a div with the intro and fields`, async () => {
    await k.open()
    let withAbout = 0
    for (const id of k.ids) {
      const { h3, toggle, body } = cardOf(id)
      expect(h3.tagName, `${id}: an h3`).toBe('H3')
      expect(h3.getAttribute('tabindex'), `${id}: the jump target`).toBe('-1')
      expect(toggle.getAttribute('type'), `${id}: a plain button`).toBe(
        'button',
      )
      expect(toggle.parentElement, `${id}: in the h3`).toBe(h3)
      expect(body.tagName, `${id}: the body is a div`).toBe('DIV')
      expect(
        body.contains(h3) || h3.contains(body),
        `${id}: the body is beside the heading`,
      ).toBe(false)
      const icon = toggle.querySelector('svg.icon')
      expect(icon, `${id}: the chevron`).not.toBeNull()
      expect(icon!.getAttribute('aria-hidden')).toBe('true')
      expect(
        [...icon!.querySelectorAll('path')].map((p) => p.getAttribute('d')),
        `${id}: chevron-down`,
      ).toEqual([CHEVRON])
      expect(
        toggle.lastElementChild,
        `${id}: the chevron follows the title`,
      ).toBe(icon)
      const buttons = [...h3.querySelectorAll('button')]
      expect(buttons[0], `${id}: the toggle comes first`).toBe(toggle)
      if (buttons.length > 1) {
        withAbout += 1
        expect(buttons, `${id}: the toggle and the About`).toHaveLength(2)
        expect(toggle.contains(buttons[1]!), `${id}: no nested control`).toBe(
          false,
        )
        expect(
          buttons[1]!.parentElement,
          `${id}: the About is inside the h3`,
        ).toBe(h3)
        expect(before(toggle, buttons[1]!), `${id}: after the toggle`).toBe(
          true,
        )
      }
    }
    if (k.hasAbout)
      expect(withAbout, 'some cards carry an About').toBeGreaterThan(0)
  })

  // ── 23 K.4 and K.18: the defaults ────────────────────────────────────────

  test(`23 K.4, ${k.label}: with nothing stored ${k.closedByDefault.length === 0 ? 'every card is open' : 'Assets is closed and the others open'}`, async () => {
    await k.open()
    expect(
      k.ids.filter((id) => !isOpen(id)),
      'the closed cards',
    ).toEqual(k.closedByDefault)
  })

  // ── 23 K.5: the memory ───────────────────────────────────────────────────

  test(`23 K.5, ${k.label}: a toggle writes the ids of the cards now closed, in page order, to ${k.storage}`, async () => {
    await k.open()
    const first = k.ids[k.ids.length - 1]!
    const second = k.ids[k.ids.length - 3]!
    press(cardOf(first).toggle)
    press(cardOf(second).toggle)
    expect(isOpen(first)).toBe(false)
    expect(stored(k), 'in the order of the page, not of the clicks').toEqual(
      k.ids.filter(
        (id) => id === second || id === first || k.closedByDefault.includes(id),
      ),
    )
  })

  test(`23 K.5, ${k.label}: the page reads the stored ids on arrival: the ones named are closed, the rest open, and ids it does not know are ignored`, async () => {
    await k.open(() =>
      localStorage.setItem(
        k.storage,
        JSON.stringify(['nope', k.ids[2], k.ids[5]]),
      ),
    )
    expect(k.ids.filter((id) => !isOpen(id))).toEqual([k.ids[2], k.ids[5]])
  })

  test(`23 K.5, ${k.label}: a value that is not an array of strings, or a storage that throws, means the defaults`, async () => {
    for (const bad of ['not json', '{"a":1}', '[1,2]', '"x"']) {
      await k.open(() => localStorage.setItem(k.storage, bad))
      expect(
        k.ids.filter((id) => !isOpen(id)),
        `${bad}: the defaults`,
      ).toEqual(k.closedByDefault)
      cleanup()
      startAt(k.hash)
    }
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('blocked')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('blocked')
    })
    await k.open()
    expect(
      k.ids.filter((id) => !isOpen(id)),
      'blocked storage: the defaults',
    ).toEqual(k.closedByDefault)
    press(cardOf(openCard(k)).toggle)
    expect(isOpen(openCard(k)), 'a toggle still works without storage').toBe(
      false,
    )
  })

  // ── 23 K.7: the controls ─────────────────────────────────────────────────

  test(`23 K.7, ${k.label}: a group named Cards, before the first card, holds Expand all then Collapse all, secondary buttons with a chevron-down each, always active`, async () => {
    const main = await k.open()
    const g = group(main)
    expect(g.tagName, 'a div').toBe('DIV')
    const firstCard = cardOf(k.ids[0]!).h3.closest('section')!
    expect(before(g, firstCard), 'before the first card').toBe(true)
    expect(
      before(within(main).getByRole('heading', { level: 1 }), g),
      'after the page heading',
    ).toBe(true)
    const buttons = within(g).getAllByRole('button')
    expect(buttons.map((b) => b.textContent?.trim())).toEqual([
      'Expand all',
      'Collapse all',
    ])
    for (const b of buttons) {
      expect(b.classList.contains('secondary'), 'secondary').toBe(true)
      expect(b.querySelector('svg.icon'), 'a chevron').not.toBeNull()
      expect(b.getAttribute('aria-disabled'), 'always active').toBeNull()
      expect(b.hasAttribute('disabled')).toBe(false)
    }
  })

  test(`23 K.7, ${k.label}: Collapse all closes every card and stores them all, Expand all opens every card and stores []; the focus stays on the pressed button`, async () => {
    const main = await k.open()
    const { expand, collapse } = controls(main)
    press(collapse)
    expect(
      k.ids.filter((id) => isOpen(id)),
      'every card is closed',
    ).toEqual([])
    expect(document.activeElement, 'the focus stays').toBe(collapse)
    expect(stored(k), 'all ids, in order').toEqual(k.ids)
    press(expand)
    expect(
      k.ids.filter((id) => !isOpen(id)),
      'every card is open',
    ).toEqual([])
    expect(document.activeElement, 'the focus stays').toBe(expand)
    expect(stored(k)).toEqual([])
  })

  test(`23 K.7, ${k.label}: a visually hidden polite status in the group says Every card is closed. or Every card is open., and the next toggle of one card empties it`, async () => {
    const main = await k.open()
    const g = group(main)
    const status = within(g).getByRole('status')
    expect(status.tagName).toBe('P')
    expect(status.classList.contains('visually-hidden'), 'not drawn').toBe(true)
    expect(status.textContent, 'empty at rest').toBe('')
    const { expand, collapse } = controls(main)
    press(collapse)
    expect(status.textContent).toBe('Every card is closed.')
    press(expand)
    expect(status.textContent).toBe('Every card is open.')
    press(cardOf(openCard(k)).toggle)
    expect(status.textContent, 'a card’s own toggle empties it').toBe('')
  })

  // ── 23 K.8 and K.9: keyboard and reader ──────────────────────────────────

  test(`23 K.8, ${k.label}: Tab goes Expand all, Collapse all, then each card's toggle in page order; a closed card holds no tab stop; closing leaves the focus on the toggle`, async () => {
    const main = await k.open()
    const { expand, collapse } = controls(main)
    const toggles = k.ids.map((id) => cardOf(id).toggle)
    const stops = tabbable(main)
    const at = [expand, collapse, ...toggles].map((el) => stops.indexOf(el))
    expect(
      at.every((i) => i >= 0),
      'every one is a tab stop',
    ).toBe(true)
    expect(at, 'in that order').toEqual([...at].sort((a, b) => a - b))
    const target = cardOf(openCard(k))
    press(target.toggle)
    expect(document.activeElement, 'closing leaves the focus').toBe(
      target.toggle,
    )
    expect(
      tabbable(main).filter((el) => target.body.contains(el)),
      'a closed card’s fields are out of the Tab order',
    ).toEqual([])
  })

  test(`23 K.9, ${k.label}: a toggle reads as a button, expanded or collapsed, in a level 3 heading, and the two buttons are named by their visible text`, async () => {
    const main = await k.open()
    const id = openCard(k)
    const { h3, toggle } = cardOf(id)
    expect(
      within(main).getAllByRole('heading', { level: 3 }).includes(h3),
      'the heading keeps its role and level',
    ).toBe(true)
    expect(toggle.getAttribute('aria-expanded')).toBe('true')
    press(toggle)
    expect(toggle.getAttribute('aria-expanded')).toBe('false')
    const { expand, collapse } = controls(main)
    expect(expand.textContent?.trim()).toBe('Expand all')
    expect(collapse.textContent?.trim()).toBe('Collapse all')
  })

  // ── 23 K.6: opened before the focus ──────────────────────────────────────

  test(`23 K.6, ${k.label}: a jump to a closed card opens it in the commit before the focus lands on its h3, and stores the open state`, async () => {
    const main = await k.open()
    const index = 6
    const id = k.ids[index]!
    press(cardOf(id).toggle)
    expect(isOpen(id), 'closed first').toBe(false)
    const { h3, body } = cardOf(id)
    const saw: boolean[] = []
    const real = h3.focus.bind(h3)
    h3.focus = () => {
      saw.push(body.hasAttribute('hidden'))
      real()
    }
    fireEvent.click(jumpEntries(main, k.jumpId)[index]!)
    expect(saw, 'the jump moved the focus once').toEqual([false])
    expect(isOpen(id), 'the card is open').toBe(true)
    expect(document.activeElement, 'the focus on the h3').toBe(h3)
    expect(stored(k), 'the open state is stored as a toggle stores it').toEqual(
      k.ids.filter((x) => k.closedByDefault.includes(x)),
    )
  })
}

// ── 23 K.6: the model page's checks and refusals ────────────────────────────

test('23 K.6, model profile page: a client check that fails on Save opens the card holding the field in the same commit, then focuses it', async () => {
  const main = await openModelPage()
  const topK = within(main).getByRole('textbox', { name: 'Top-k' })
  fireEvent.change(topK, { target: { value: 'abc' } })
  const id = 'sampling'
  press(cardOf(id).toggle)
  expect(isOpen(id), 'closed with the error in it').toBe(false)
  const { body } = cardOf(id)
  const saw: boolean[] = []
  const real = topK.focus.bind(topK)
  topK.focus = () => {
    saw.push(body.hasAttribute('hidden'))
    real()
  }
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(saw).toEqual([false]))
  expect(isOpen(id), 'the card is open again').toBe(true)
  expect(document.activeElement, 'the focus is on the field').toBe(topK)
})

test('23 K.6, model profile page: a 422 naming a field opens its card before the focus, and one naming no field opens nothing', async () => {
  const body = {
    key: 'not-one-of',
    args: ['pooling', 'weird', 'default, none, mean'],
    field: 'pooling',
  }
  let answer: () => Response = () => reply(422, body)
  startAt(`#/profiles/model/${MODEL}`)
  fakeBff({
    modelProfile: () => reply(200, modelProfileDoc({}, { revision: 'r1' })),
    modelProfileSave: () => answer(),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(
      document.getElementById('model-profile-card-embeddings'),
    ).not.toBeNull(),
  )
  const pooling = within(main).getByRole('combobox', {
    name: en('model-profile-pooling'),
  })
  fireEvent.change(pooling, { target: { value: 'rank' } })
  const id = 'embeddings'
  press(cardOf(id).toggle)
  expect(isOpen(id), 'closed with the field in it').toBe(false)
  const save = within(main).getByRole('button', { name: en('save-button') })
  fireEvent.click(save)
  await waitFor(() => expect(isOpen(id), 'opened by the refusal').toBe(true))
  expect(document.activeElement, 'the focus on the field').toBe(pooling)
  press(cardOf(id).toggle)
  answer = () => reply(422, { key: 'frobnicated', args: ['x'] })
  fireEvent.click(save)
  await waitFor(() =>
    expect(within(main).queryAllByRole('alert').length).toBeGreaterThan(0),
  )
  expect(isOpen(id), 'a refusal with no field opens nothing').toBe(false)
})

test('23 K.6, entry page: a GPU weight that fails the check opens the Common card, which holds the GPUs (86.21), before the focus moves to the weight', async () => {
  const main = await openEntryPage()
  const weight = main.querySelector<HTMLInputElement>(
    '#model-profile-gpu-weight-ROCm0',
  )
  expect(weight, 'the weight field of ROCm0').not.toBeNull()
  fireEvent.change(weight!, { target: { value: 'x' } })
  press(cardOf('common').toggle)
  expect(isOpen('common'), 'closed with the error in it').toBe(false)
  const { body } = cardOf('common')
  const saw: boolean[] = []
  const real = weight!.focus.bind(weight!)
  weight!.focus = () => {
    saw.push(body.hasAttribute('hidden'))
    real()
  }
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(saw).toEqual([false]))
  expect(isOpen('common'), 'the card is open again').toBe(true)
})

// ── 23 K.5: Discard leaves the cards ────────────────────────────────────────

test('23 K.5, model profile page: Discard leaves every card as it is', async () => {
  const main = await openModelPage()
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-k' }), {
    target: { value: '7' },
  })
  press(cardOf('vision').toggle)
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  expect(isOpen('vision'), 'still closed after Discard').toBe(false)
  expect(isOpen('assets'), 'Assets as it was').toBe(false)
})

// ── 23 K.2 and K.10: the look ───────────────────────────────────────────────

/** Puts index.css in the document, so jsdom's own cascade answers
 *  `getComputedStyle` as the browser would. */
function installSheet() {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const style = document.createElement('style')
  style.setAttribute('data-test', 'sheet')
  style.textContent = css
  document.head.append(style)
}

afterEach(() => {
  document.head
    .querySelectorAll('style[data-test="sheet"]')
    .forEach((el) => el.remove())
})

test('23 K.2: the toggle is the Assets toggle’s look on every card: no border or fill, as wide as its title (no full width), at least 32 px high', async () => {
  await openModelPage()
  installSheet()
  for (const id of ['kv-cache', 'assets']) {
    const { toggle } = cardOf(id)
    const s = window.getComputedStyle(toggle)
    expect(
      !!(
        ['none', '0px', '0'].includes(s.borderStyle) ||
        s.borderWidth === '0px' ||
        s.border === 'none' ||
        s.borderTopStyle === 'none'
      ),
      `${id}: no border (${s.border})`,
    ).toBe(true)
    expect(
      !!(
        ['none', 'transparent', ''].includes(s.backgroundColor) ||
        s.background === 'none' ||
        s.backgroundColor === 'rgba(0, 0, 0, 0)'
      ),
      `${id}: no fill (${s.background})`,
    ).toBe(true)
    expect(s.width, `${id}: not the card's full width`).not.toBe('100%')
    expect(
      Number.parseFloat(s.minHeight),
      `${id}: at least 32 px high`,
    ).toBeGreaterThanOrEqual(32)
  }
})

test('23 K.10: the group of the two buttons is a wrapping flex row with a --space-2 gap', async () => {
  const main = await openModelPage()
  installSheet()
  const s = window.getComputedStyle(group(main))
  expect(s.display, 'a flex row').toBe('flex')
  expect(s.flexWrap, 'wrapping').toBe('wrap')
  expect(
    ['var(--space-2)', 'var(--space-2) var(--space-2)'],
    'the --space-2 gap',
  ).toContain(s.gap)
})

// ── 23 K.12: the strings ────────────────────────────────────────────────────

test('23 K.12: en_US.json holds the five keys of K1 with the English of the brief, and the controls label is the group’s name', () => {
  const table: Record<string, string> = strings
  const keys: [string, string][] = [
    ['cards-controls-label', 'Cards'],
    ['cards-expand-all', 'Expand all'],
    ['cards-collapse-all', 'Collapse all'],
    ['cards-all-expanded', 'Every card is open.'],
    ['cards-all-collapsed', 'Every card is closed.'],
  ]
  expect(
    keys.filter(([key, text]) => table[key] !== text).map(([key]) => key),
    'keys missing or with other text',
  ).toEqual([])
  expect(
    Object.keys(table)
      .filter((key) => key.startsWith('cards-'))
      .sort(),
    'exactly those five',
  ).toEqual(keys.map(([key]) => key).sort())
})

// ── 23 K.11: a closed card's values are still saved ─────────────────────────

test('23 K.11, model profile page: a Save with every card closed sends the edits made in two cards now closed (the model profile save sends the keys it changed)', async () => {
  const main = await openModelPage()
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-k' }), {
    target: { value: '7' },
  })
  fireEvent.change(
    within(main).getByRole('textbox', {
      name: en('model-profile-cache-reuse'),
    }),
    { target: { value: '300' } },
  )
  press(controls(main).collapse)
  expect(
    ['sampling', 'kv-cache'].map((id) => isOpen(id)),
    'both cards are closed',
  ).toEqual([false, false])
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(
      lastBff.calls.filter(
        (c) => c.method === 'PUT' && c.path.includes('/api/profiles/model/'),
      ),
    ).toHaveLength(1),
  )
  const put = lastBff.calls.find((c) => c.method === 'PUT')!
  const values = (put.body as { values: Record<string, unknown> }).values
  expect(String(values['top-k']), 'the edited field').toBe('7')
  expect(
    String(values['cache-reuse']),
    'the edit of a second closed card',
  ).toBe('300')
})

test('23 K.11, entry page: a Save with every card closed sends the edited weight and an untouched field of a closed card', async () => {
  const main = await openEntryPage()
  const weight = main.querySelector<HTMLInputElement>(
    '#model-profile-gpu-weight-CUDA0',
  )
  expect(weight, 'the weight field of CUDA0').not.toBeNull()
  fireEvent.change(weight!, { target: { value: '5' } })
  press(controls(main).collapse)
  expect(
    ['gpu', 'kv-cache'].map((id) => isOpen(id)),
    'both cards are closed',
  ).toEqual([false, false])
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(lastBff.calls.filter((c) => c.method === 'PUT')).toHaveLength(1),
  )
  const put = lastBff.calls.find((c) => c.method === 'PUT')!
  const values = (put.body as { values: Record<string, unknown> }).values
  expect(String(values['tensor-split']), 'the edited weights').toBe('5,1')
  expect(
    String(values['cache-type-k']),
    'an untouched field of a closed card',
  ).toBe('f16')
})

// ── 23 K.10 (UX check, round 2): the toggle, the buttons and the gaps ───────

test('23 K.10 (R1): a card toggle holds its title in a span that may shrink and break anywhere, so a one-word title breaks at 320 px and the chevron stays in the card', async () => {
  await openModelPage()
  installSheet()
  for (const id of ['assets', 'kv-cache', 'sampling']) {
    const { toggle } = cardOf(id)
    const title = toggle.querySelector('span')
    expect(title, `${id}: the title is in a span`).not.toBeNull()
    expect(
      title!.querySelector('svg'),
      `${id}: the chevron is beside the span, not in it`,
    ).toBeNull()
    expect(title!.textContent?.trim(), `${id}: the span is the title`).toBe(
      toggle.textContent?.trim(),
    )
    const s = window.getComputedStyle(title!)
    expect(s.minWidth, `${id}: it may shrink`).toBe('0px')
    expect(s.overflowWrap, `${id}: it breaks anywhere`).toBe('anywhere')
  }
})

test('23 K.10 (R3): the buttons of the Cards group are inline-flex rows with a centred, --space-2 spaced icon, as the run buttons are', async () => {
  const main = await openModelPage()
  installSheet()
  for (const b of within(group(main)).getAllByRole('button')) {
    const s = window.getComputedStyle(b)
    expect(s.display, `${b.textContent}: inline-flex`).toBe('inline-flex')
    expect(s.alignItems, `${b.textContent}: centred`).toBe('center')
    expect(['var(--space-2)', 'var(--space-2) var(--space-2)']).toContain(s.gap)
  }
})

test('23 K.10 (R4): the Cards group keeps a --space-3 margin above and below, and a closed card’s heading keeps no bottom margin', async () => {
  const main = await openModelPage()
  installSheet()
  const g = window.getComputedStyle(group(main))
  expect(
    g.marginBlock === 'var(--space-3)' ||
      (g.marginTop === 'var(--space-3)' && g.marginBottom === 'var(--space-3)'),
    `the group's block margin is --space-3 (${g.marginBlock})`,
  ).toBe(true)
  press(controls(main).collapse)
  for (const id of ['kv-cache', 'sampling']) {
    expect(
      window.getComputedStyle(cardOf(id).h3).marginBottom,
      `${id}: a closed card's heading has a 0 bottom margin`,
    ).toBe('0px')
  }
})
