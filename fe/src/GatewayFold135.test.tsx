// fe/src/GatewayFold135.test.tsx
// Brief 135 (fe/briefs/135-traffic-fold.md), slice LT8: folding a branch or
// the whole tree of the live traffic window, remembered in this browser.
// "135 LT135.n" is the brief's criterion n. Enter and Space are the native
// button's; room, height and look on screen are the UX check's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act, cleanup, fireEvent, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { stateLabel } from './StateBadge.tsx'
import { en, navigate, reply, startAt } from './test/bff.ts'
import { declOf, rulesOf } from './test/css.ts'
import {
  all,
  block,
  CHAT,
  EMBED,
  embedder,
  EMBEDDINGS,
  frame,
  inst,
  main,
  model,
  openTraffic,
  RESPONSES,
  routes,
  row,
  settle,
  speeds,
  step,
  SWIFT,
  text,
  TWO,
  type Obj,
} from './test/traffic.tsx'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  localStorage.clear()
  startAt('')
})

const KEY = 'pai-cards:traffic'
const stored = () => JSON.parse(localStorage.getItem(KEY) ?? 'null') as unknown
const store = (value: unknown) =>
  localStorage.setItem(KEY, JSON.stringify(value))

const css = () =>
  rulesOf(readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'))

/** A selector jsdom cannot match (a pseudo-element) matches nothing. */
function matches(el: Element, selector: string) {
  try {
    return el.matches(selector)
  } catch {
    return false
  }
}

/** A branch: the path's button in its heading. */
function toggle(heading: string) {
  const button = block(heading).querySelector<HTMLButtonElement>('h2 > button')
  expect(button, `the button of ${heading}`).not.toBeNull()
  return button!
}
const node = (heading: string) =>
  block(heading).querySelector<HTMLElement>(':scope > .gateway-node')!
const leaves = (heading: string) => all('li.gateway-leaf', block(heading))
const isOpen = (heading: string) =>
  toggle(heading).getAttribute('aria-expanded') === 'true'
const foldAll = () => {
  const b = main().querySelector<HTMLButtonElement>('#gateway-traffic-fold')
  expect(b, '#gateway-traffic-fold').not.toBeNull()
  return b!
}
async function press(el: HTMLElement) {
  fireEvent.click(el)
  await settle()
}

const CH = '/chat/completions'
const RE = '/responses'
const EM = '/embeddings'

/** Folds one branch and returns the page. */
async function folded(
  options: Parameters<typeof openTraffic>[0] = {},
  heading = CH,
) {
  const page = await openTraffic(options)
  await press(toggle(heading))
  return page
}

// ── LT135.1, .2: the branch's button ────────────────────────────────────

test('135 LT135.1: a path with rows holds in its h2 only a button with the code and a chevron, open, controlling the list; its name is the path', async () => {
  await openTraffic()
  const h2 = block(CH).querySelector('h2')!
  const button = toggle(CH)
  expect(Array.from(h2.childNodes)).toEqual([button])
  expect(button.getAttribute('type')).toBe('button')
  expect(button.querySelector(':scope > code')?.textContent).toBe(CH)
  expect(button.lastElementChild?.matches('svg[aria-hidden="true"]')).toBe(true)
  expect(within(main()).getByRole('button', { name: CH })).toBe(button)
  expect(button.getAttribute('aria-expanded')).toBe('true')
  const ul = block(CH).querySelector('ul')!
  expect(ul.id).not.toBe('')
  expect(button.getAttribute('aria-controls')).toBe(ul.id)
  expect(ul.getAttribute('aria-labelledby')).toBe(h2.id)
  await press(button)
  expect(within(main()).getByRole('button', { name: CH })).toBe(button)
})

test('135 LT135.1: Paths not known folds; a path the gateway answers, one with no model, Clients and Gateway have no button', async () => {
  await openTraffic({
    body: () => routes(model(SWIFT, [inst({ endpoints: null })])),
  })
  expect(toggle(en('gateway-traffic-unknown-paths')).textContent).toBe(
    en('gateway-traffic-unknown-paths'),
  )
  expect(all('.gateway-tree button')).toHaveLength(1)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await openTraffic()
  expect(
    all('.gateway-tree button').map((b) => b.textContent),
    'chat, responses, embeddings',
  ).toEqual([CH, RE, EM])
})

test('135 LT135.1, .2: the chevron is turned 180 degrees while open and not while folded, with no transition; the button is 28 px at least, with no border or fill', async () => {
  await openTraffic()
  const rules = css()
  const value = (el: Element, prop: string) =>
    rules
      .filter((r) => !r.inAt && matches(el, r.selector))
      .map((r) => declOf(r.body, prop))
      .filter((v) => v !== undefined)
      .at(-1)
  const icon = () => toggle(CH).querySelector('svg')!
  expect(value(icon(), 'transform') ?? value(icon(), 'rotate')).toMatch(
    /180deg/,
  )
  expect(value(icon(), 'transition')).toBeUndefined()
  await press(toggle(CH))
  expect(
    value(icon(), 'transform') ?? value(icon(), 'rotate') ?? '',
  ).not.toMatch(/180deg/)
  const mine = rules
    .filter((r) => !r.inAt && /gateway/.test(r.selector))
    .filter((r) => matches(toggle(CH), r.selector))
  const own = (prop: string) =>
    mine.map((r) => declOf(r.body, prop)).find((v) => v !== undefined)
  expect(own('min-height')).toBe('28px')
  expect(own('border') ?? own('border-style')).toMatch(/^(0|none)$/)
  expect(own('background') ?? own('background-color')).toMatch(
    /^(none|transparent)$/,
  )
  expect(own('color')).toBe('var(--text)')
})

// ── LT135.3: folding ────────────────────────────────────────────────────

test('135 LT135.3: a press takes the rows and their list out of the page, another brings them back as the last frame says; the other branches stay', async () => {
  const page = await openTraffic()
  await press(toggle(CH))
  expect(toggle(CH).getAttribute('aria-expanded')).toBe('false')
  expect(toggle(CH).getAttribute('aria-controls')).toBeNull()
  expect(block(CH).querySelector('ul')).toBeNull()
  expect(leaves(RE)).toHaveLength(1)
  expect(isOpen(RE)).toBe(true)
  await page.send(frame([row({ answering: 2 })]))
  await press(toggle(CH))
  expect(leaves(CH)).toHaveLength(1)
  expect(text(leaves(CH)[0]!.querySelector('.gateway-serving'))).toBe(
    en('gateway-traffic-serving', '2'),
  )
})

test('135 LT135.3, .9: Paths not known keeps its hint folded, under no serving', async () => {
  const heading = en('gateway-traffic-unknown-paths')
  await folded(
    { body: () => routes(model(SWIFT, [inst({ endpoints: null })])) },
    heading,
  )
  expect(leaves(heading)).toEqual([])
  expect(text(node(heading))).toContain(
    en('gateway-traffic-unknown-paths-hint'),
  )
})

// ── LT135.4, .6, .7, .8: the whole tree, focus, Tab, what is said ───────

test('135 LT135.4: button.secondary in the bar after the h1: Collapse all folds every branch, then reads Expand all and opens every one', async () => {
  await openTraffic()
  const b = foldAll()
  const bar = main().querySelector('.traffic-bar')!
  expect(b.parentElement).toBe(bar)
  expect(b.previousElementSibling?.tagName).toBe('H1')
  expect(b.nextElementSibling?.matches('.gateway-routes-live')).toBe(true)
  expect(b.getAttribute('type')).toBe('button')
  expect(b.classList.contains('secondary')).toBe(true)
  expect(b.firstElementChild?.matches('svg[aria-hidden="true"]')).toBe(true)
  expect(text(b)).toBe(en('cards-collapse-all'))
  expect(b.getAttribute('aria-expanded')).toBeNull()
  expect(b.getAttribute('aria-pressed')).toBeNull()
  await press(b)
  expect(all('li.gateway-leaf')).toEqual([])
  expect([CH, RE, EM].map(isOpen)).toEqual([false, false, false])
  expect(all('.gateway-tree > .gateway-path')).toHaveLength(4)
  expect(text(foldAll())).toBe(en('cards-expand-all'))
  await press(foldAll())
  expect([CH, RE, EM].map(isOpen)).toEqual([true, true, true])
  expect(text(foldAll())).toBe(en('cards-collapse-all'))
})

test('135 LT135.4: with some branches folded it reads Collapse all, and with each folded by hand, Expand all', async () => {
  await folded()
  expect(text(foldAll())).toBe(en('cards-collapse-all'))
  await press(toggle(RE))
  await press(toggle(EM))
  expect(text(foldAll())).toBe(en('cards-expand-all'))
})

test('135 LT135.4: it stays with Live updates Off', async () => {
  await openTraffic()
  await press(main().querySelector<HTMLElement>('#gateway-routes-live')!)
  await press(foldAll())
  expect(all('li.gateway-leaf')).toEqual([])
})

test('135 LT135.4: it stays after the session’s end, and folds', async () => {
  let over = false
  await openTraffic({
    gatewayRoutes: () =>
      over
        ? reply(401, { key: 'session-required', args: [] })
        : reply(200, TWO),
  })
  over = true
  await step(5000)
  expect(text(main())).toContain(en('gateway-traffic-session-ended'))
  await press(foldAll())
  expect(all('li.gateway-leaf')).toEqual([])
})

test.each<[string, Parameters<typeof openTraffic>[0]]>([
  ['loading', { gatewayRoutes: () => new Promise<Response>(() => undefined) }],
  ['no model', { body: () => routes() }],
  [
    'off',
    {
      gatewayRoutes: () => reply(503, { key: 'gateway-unreachable', args: [] }),
      gatewayEnabled: () =>
        reply(200, { installed: true, enabled: false, state: 'inactive' }),
    },
  ],
])(
  '135 LT135.4: with no branch on screen (%s) there is no button (the control: with a tree there is)',
  async (_, options) => {
    await openTraffic(options)
    await step(1000)
    expect(main().querySelector('#gateway-traffic-fold')).toBeNull()
    cleanup()
    vi.useRealTimers()
    startAt('#/')
    await openTraffic()
    foldAll()
  },
)

test.each(['branch', 'whole tree'])(
  '135 LT135.6: after a press on the %s button the focus is on it, also when it was on a link that folds away',
  async (which) => {
    await openTraffic()
    const link = leaves(CH)[0]!.querySelector('a')!
    act(() => link.focus())
    const b = which === 'branch' ? toggle(CH) : foldAll()
    await press(b)
    expect(link.isConnected).toBe(false)
    expect(document.activeElement).toBe(b)
  },
)

test('135 LT135.6: an answer that leaves the focused branch with no rows moves the focus to the h1', async () => {
  let body = TWO
  await openTraffic({ body: () => body })
  act(() => toggle(EM).focus())
  body = routes(model(SWIFT, [inst()]))
  await step(5000)
  expect(all('.gateway-tree h2 button').map((b) => b.textContent)).toEqual([
    CH,
    RE,
  ])
  expect(document.activeElement).toBe(main().querySelector('h1'))
})

test('135 LT135.7: Tab: Collapse all, Live updates, Animation, the box, then each path’s button and, if open, its links', async () => {
  await folded()
  const stops = all(
    'a[href], button:not([disabled]), input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"])',
  )
  expect(stops).toEqual([
    foldAll(),
    main().querySelector('#gateway-routes-live'),
    main().querySelector('#gateway-traffic-animation'),
    main().querySelector('#gateway-routes'),
    // 136 LT136.12: Speed history before the tree.
    main().querySelector('#gateway-speeds a[href="#/speeds"]'),
    toggle(CH),
    toggle(RE),
    leaves(RE)[0]!.querySelector('a'),
    toggle(EM),
    leaves(EM)[0]!.querySelector('a'),
  ])
})

test('135 LT135.8: the whole tree’s press is said in the hidden status; a branch’s says nothing there', async () => {
  await openTraffic()
  const status = () => text(main().querySelector('#gateway-routes-status'))
  await press(toggle(CH))
  expect(status()).toBe('')
  await press(foldAll())
  expect(status()).toBe(en('gateway-traffic-all-folded'))
  await press(foldAll())
  expect(status()).toBe(en('gateway-traffic-all-open'))
})

// ── LT135.9 to .11: what a folded branch says ───────────────────────────

/** Swift on many instances, by id, all answering on chat. */
const many = (...instances: Obj[]) =>
  routes(
    model(
      SWIFT,
      instances.map((over, i) =>
        inst({
          id: `0000000${i}`,
          port: 23700 + i,
          service: null,
          endpoints: [CHAT],
          ...over,
        }),
      ),
    ),
  )
const rowAt = (i: number, over: Obj) => row({ id: `0000000${i}`, ...over })
const speedAt = (i: number, over: Obj) => speeds({ id: `0000000${i}`, ...over })

const states = () =>
  Array.from(node(CH).querySelector('.gateway-fold-states')?.children ?? [])

test('135 LT135.9: after the heading, one item per state of the rows with how many, each with its shape, in the brief’s order, no zero', async () => {
  const down = { health: 'unknown', routed: false }
  await folded({
    body: () =>
      many(
        { state: 'unknown', ...down },
        { state: 'inactive', ...down },
        { state: 'inactive', startable: true, ...down },
        { state: 'active' },
        { state: 'active' },
        { state: 'deactivating', ...down },
        { state: 'activating', ...down },
        { state: 'failed', ...down },
      ),
  })
  const say = (count: number, words: string) =>
    en('gateway-traffic-fold-state', String(count), words)
  expect(states().map(text)).toEqual([
    say(1, stateLabel('failed')),
    say(1, stateLabel('activating')),
    say(1, stateLabel('deactivating')),
    say(2, stateLabel('active')),
    say(1, en('gateway-routes-on-request')),
    say(1, stateLabel('inactive')),
    say(1, stateLabel('unknown')),
  ])
  for (const item of states())
    expect(item.querySelector('.shape[aria-hidden="true"]')).not.toBeNull()
  const onRequest = states()[4]!
  expect(
    onRequest.matches('[data-word="on-request"]') ||
      onRequest.querySelector('[data-word="on-request"]') !== null,
  ).toBe(true)
  expect(node(CH).children[0]!.tagName).toBe('H2')
  expect(node(CH).children[1]!.matches('span.gateway-fold-states')).toBe(true)
})

test('135 LT135.9: rows with a reason are counted in a muted Notes item after the states; none, no item; an open branch has neither', async () => {
  const quiet = { health: 'down', routed: false }
  const body = () =>
    many(
      quiet,
      { health: 'unknown', routed: false },
      {},
      { endpoints: [RESPONSES] },
    )
  await openTraffic({ body })
  expect(node(CH).querySelector('.gateway-fold-states')).toBeNull()
  await press(toggle(CH))
  const notes = node(CH).children[2]!
  expect(notes.matches('span.muted')).toBe(true)
  expect(text(notes)).toBe(en('gateway-traffic-fold-notes', '2'))
  await press(toggle(RE))
  expect(node(RE).querySelector('.gateway-fold-states')).not.toBeNull()
  expect(node(RE).querySelector(':scope > span.muted')).toBeNull()
})

test('135 LT135.9: with no frame and with Live updates Off the states stay, and no number', async () => {
  await folded()
  await press(main().querySelector<HTMLElement>('#gateway-routes-live')!)
  expect(states().map(text)).toEqual([
    en('gateway-traffic-fold-state', '1', stateLabel('active')),
  ])
  expect(
    node(CH).querySelector(
      '.gateway-serving, .gateway-chips, .gateway-leaf-speed',
    ),
  ).toBeNull()
})

test('135 LT135.10: the node’s chips are its own counts plus its rows’: a held or queued request counted once', async () => {
  const page = await folded({ body: () => many({}, {}) })
  await page.send(
    frame([
      rowAt(0, { reading: 1 }),
      rowAt(1, { answering: 2 }),
      row({ model: null, engine: null, id: null, queued: 1 }),
    ]),
  )
  expect(text(node(CH).querySelector('.gateway-serving'))).toBe(
    en('gateway-traffic-serving', '3'),
  )
  expect(all('.gateway-chips > span', node(CH)).map(text)).toEqual([
    en('gateway-traffic-in', '1'),
    en('gateway-traffic-out', '2'),
    en('gateway-traffic-waiting', '1'),
  ])
})

test('135 LT135.10: answered is summed too, and Paths not known sums its rows’ serving', async () => {
  const heading = en('gateway-traffic-unknown-paths')
  const body = () => many({ endpoints: null }, { endpoints: null })
  const page = await folded({ body }, heading)
  await page.send(frame([rowAt(0, { working: 1 }), rowAt(1, {})]))
  expect(text(node(heading).querySelector('.gateway-serving'))).toBe(
    en('gateway-traffic-serving', '1'),
  )
  await page.send(frame([rowAt(0, { answered: 3 }), rowAt(1, { answered: 2 })]))
  expect(all('.gateway-chips > span', node(heading)).map(text)).toEqual([
    en('gateway-traffic-answered', '5'),
  ])
})

test.each<[string, Obj, Obj, Obj, () => string[]]>([
  [
    'every answering row has its rate: their sum, a row not answering left out',
    { answering: 1 },
    { answeringRate: 41.7 },
    { answeringRate: 20 },
    () => [en('gateway-traffic-speed-answering', '61.7')],
  ],
  [
    'one answering row has none: no figure, never a part',
    { answering: 1 },
    { answeringRate: 41.7 },
    { answeringRate: null, lastAnsweringRate: 44 },
    () => [],
  ],
  [
    'each phase apart: reading summed while answering has no figure',
    { working: 1 },
    { readingRate: 100, answeringRate: 41.7 },
    { readingRate: 40, written: 9 },
    () => [en('gateway-traffic-speed-reading', (140).toLocaleString())],
  ],
])('135 LT135.11: %s', async (_, phases, one, two, want) => {
  const page = await folded({ body: () => many({}, {}, {}) })
  await page.send(
    frame(
      [rowAt(0, phases), rowAt(1, phases), rowAt(2, {})],
      [
        speedAt(0, one),
        speedAt(1, two),
        speedAt(2, { answeringRate: 500, readingRate: 500 }),
      ],
    ),
  )
  expect(
    node(CH).querySelector('.gateway-serving'),
    'the node has its numbers',
  ).not.toBeNull()
  const speed = node(CH).querySelector('span.gateway-leaf-speed')
  expect(Array.from(speed?.children ?? []).map(text)).toEqual(want())
  if (want().length === 0) expect(speed).toBeNull()
})

test('135 LT135.11: no row serving, the node says no speed, no last answer and no count', async () => {
  const page = await folded()
  await page.send(
    frame([row()], [speeds({ lastAnsweringRate: 44, written: 9 })]),
  )
  expect(node(CH).querySelector('.gateway-leaf-speed')).toBeNull()
  expect(node(CH).querySelector('.gateway-fold-states')).not.toBeNull()
})

// The review's finding: a sum that leaves out the path's own requests is a
// part of the whole.
const own = { model: null, engine: null, id: null }

test.each<[string, Obj, string[]]>([
  ['reading', { reading: 1 }, ['gateway-traffic-speed-answering']],
  ['answering', { answering: 1 }, ['gateway-traffic-speed-reading']],
  ['working, which is both phases', { working: 1 }, []],
])(
  '135 LT135.11: the path’s own requests, on no row, %s: no sum for that phase',
  async (_, counts, kept) => {
    const page = await folded({ body: () => many({}, {}) })
    const rows = [rowAt(0, { working: 1 }), rowAt(1, {})]
    const engines = [speedAt(0, { readingRate: 50, answeringRate: 20 })]
    const figures = () =>
      Array.from(
        node(CH).querySelector('span.gateway-leaf-speed')?.children ?? [],
      ).map(text)
    const rates: Record<string, string> = {
      'gateway-traffic-speed-reading': '50.0',
      'gateway-traffic-speed-answering': '20.0',
    }
    await page.send(frame(rows, engines))
    expect(figures(), 'the control: both sums').toHaveLength(2)
    await page.send(frame([...rows, row({ ...own, ...counts })], engines))
    expect(figures()).toEqual(kept.map((key) => en(key, rates[key]!)))
  },
)

// ── LT135.12, .13: the line and the waves ───────────────────────────────

/** Boxes for jsdom: a path's node ends the line at x 76, a row at x 500. */
function boxes() {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      let b = { x: 0, y: 0, width: 0, height: 0 }
      const path = this.closest('.gateway-path')
      const nth = path
        ? Array.from(path.parentElement!.children)
            .filter((e) => e.matches('.gateway-path'))
            .indexOf(path)
        : 0
      if (this.matches('li.gateway-leaf'))
        b = { x: 500, y: 260 + 300 * nth, width: 300, height: 64 }
      else if (path && this.matches('.gateway-node'))
        b = { x: 76, y: 200 + 300 * nth, width: 160, height: 40 }
      else if (this.matches('.gateway-tree > .gateway-node'))
        b = { x: 0, y: 0, width: 100, height: 40 }
      return {
        ...b,
        top: b.y,
        left: b.x,
        right: b.x + b.width,
        bottom: b.y + b.height,
        toJSON: () => b,
      } as DOMRect
    },
  )
}

const lines = () => all('path.gateway-line')
const waves = (direction: 'in' | 'out') =>
  all(`path.gateway-wave[data-direction="${direction}"]`).filter((p) =>
    (p.getAttribute('d') ?? '').startsWith('M'),
  )
const farX = (p: Element) =>
  Math.max(
    ...[...p.getAttribute('d')!.matchAll(/[ML]\s*(-?[\d.]+)/g)].map((m) =>
      Number(m[1]),
    ),
  )

test('135 LT135.12, .13: at the press the branch has one line, to its node, before any frame is run, and its rows’ waves cross it', async () => {
  boxes()
  const page = await openTraffic({ body: () => many({}, {}) })
  await page.send(frame([rowAt(0, { reading: 1 }), rowAt(1, { answering: 1 })]))
  const before = lines().length
  expect(waves('in').length, 'the control').toBeGreaterThan(0)
  fireEvent.click(toggle(CH))
  expect(lines()).toHaveLength(before - 2)
  await step(50)
  expect(waves('in')).toHaveLength(1)
  expect(waves('out')).toHaveLength(1)
  for (const wave of [...waves('in'), ...waves('out')])
    expect(farX(wave), 'ends at the node').toBeLessThan(90)
})

test.each<[string, Obj, string | null]>([
  ['a row working', { working: 1 }, 'working'],
  ['a row’s request held', { held: 1 }, 'waiting'],
  ['nothing', {}, null],
])(
  '135 LT135.12: the folded line’s state is the summed counts’: %s',
  async (_, counts, state) => {
    const page = await folded({ body: () => many({}, {}) })
    await page.send(frame([rowAt(0, counts)]))
    expect(node(CH).getAttribute('data-state')).toBe(state)
    expect(
      lines().filter((l) => l.getAttribute('data-state') === state).length,
    ).toBeGreaterThan(0)
  },
)

test('135 LT135.12: a row’s pulse crosses the path’s line in its place', async () => {
  boxes()
  const page = await folded({ body: () => many({}, {}) })
  await page.send(frame([rowAt(0, {})]))
  await page.send(frame([rowAt(0, { sent: 1 })]))
  expect(waves('in')).toHaveLength(1)
  expect(farX(waves('in')[0]!)).toBeLessThan(90)
})

// The review's finding: a pulse in flight on a row's line must not keep the
// loop running over a line that is gone.
test('135 LT135.13: a row’s pulse under way at the press goes on in the path’s line or ends: no frame is asked for that paints nothing', async () => {
  boxes()
  const page = await openTraffic({ body: () => many({}, {}) })
  let pending: FrameRequestCallback[] = []
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) =>
    pending.push(cb),
  )
  vi.stubGlobal('cancelAnimationFrame', () => undefined)
  /** 50 ms on, and the frames asked for run. */
  const tick = async () => {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(50)
      const due = pending
      pending = []
      for (const cb of due) cb(performance.now())
    })
    await settle()
  }
  await page.send(frame([rowAt(0, {})]))
  await page.send(frame([rowAt(0, { sent: 1 })]))
  for (let i = 0; i < 4; i++) await tick()
  expect(waves('in'), 'the control: a pulse under way').toHaveLength(1)
  await press(toggle(CH))
  for (let i = 0; i < 40; i++) {
    await tick()
    if (pending.length === 0) continue
    expect(waves('in'), `frame ${i} after the press`).toHaveLength(1)
    expect(farX(waves('in')[0]!), 'on the path’s line').toBeLessThan(90)
  }
  expect(pending, 'the loop ended').toEqual([])
})

// ── LT135.14: while folded ──────────────────────────────────────────────

test('135 LT135.14: a frame, an error and a model that comes change the node’s words and never unfold it', async () => {
  let body = TWO
  const page = await folded({ body: () => body })
  body = routes(
    model(SWIFT, [inst({ state: 'failed', health: 'down', routed: false })]),
    model(EMBED, [embedder()]),
    model('Zed', [inst({ id: 'aaaaaaaa', port: 23999 })]),
  )
  await step(5000)
  await page.send(frame([row({ answering: 1 })]))
  expect(isOpen(CH)).toBe(false)
  expect(leaves(CH)).toEqual([])
  expect(states().map(text)).toEqual([
    en('gateway-traffic-fold-state', '1', stateLabel('failed')),
    en('gateway-traffic-fold-state', '1', stateLabel('active')),
  ])
  expect(leaves(RE)).toHaveLength(2)
})

// ── LT135.16 to .19: remembered ─────────────────────────────────────────

test('135 LT135.16, .19: each press writes the folded endpoints, in full, keeping the others and those not on screen', async () => {
  store(['/v1/gone'])
  await openTraffic()
  await press(toggle(CH))
  expect(stored()).toEqual(['/v1/gone', CHAT])
  await press(toggle(RE))
  expect(stored()).toEqual(['/v1/gone', CHAT, RESPONSES])
  await press(toggle(CH))
  expect(stored()).toEqual(['/v1/gone', RESPONSES])
})

test('135 LT135.19: Collapse all adds the branches on screen and keeps the others; Expand all leaves an empty list', async () => {
  store(['/v1/gone'])
  await openTraffic()
  await press(foldAll())
  expect(stored()).toEqual(
    expect.arrayContaining(['/v1/gone', CHAT, RESPONSES, EMBEDDINGS]),
  )
  expect(stored()).toHaveLength(4)
  await press(foldAll())
  expect(stored()).toEqual([])
})

test('135 LT135.16: Paths not known is kept as "unknown"', async () => {
  await folded(
    { body: () => routes(model(SWIFT, [inst({ endpoints: null })])) },
    en('gateway-traffic-unknown-paths'),
  )
  expect(stored()).toEqual(['unknown'])
})

test('135 LT135.19: an answer or a frame writes nothing', async () => {
  const page = await folded()
  const write = vi.spyOn(Storage.prototype, 'setItem')
  await step(15_000)
  await page.send(frame([row({ answering: 1 })]))
  expect(write.mock.calls.filter(([key]) => key === KEY)).toEqual([])
})

test('135 LT135.17: what is stored is folded from the tree’s first paint: no row of it is ever in the page', async () => {
  store([CHAT])
  let seen = false
  const watch = new MutationObserver((records) => {
    for (const r of records)
      for (const n of r.addedNodes)
        if (n instanceof Element)
          for (const li of [n, ...n.querySelectorAll('li.gateway-leaf')])
            if (
              li.matches('li.gateway-leaf') &&
              li.closest('.gateway-path')?.querySelector('h2')?.textContent ===
                CH
            )
              seen = true
  })
  watch.observe(document.body, { childList: true, subtree: true })
  await openTraffic()
  watch.disconnect()
  expect(isOpen(CH)).toBe(false)
  expect(seen).toBe(false)
  expect(isOpen(RE)).toBe(true)
})

test.each<[string, string]>([
  ['not JSON', '['],
  ['not a list', '{"/v1/chat/completions":true}'],
  ['a list not of texts', `["${CHAT}",3]`],
])(
  '135 LT135.17: a stored value that is %s leaves every branch open, and a press still folds and writes a good one',
  async (_, value) => {
    localStorage.setItem(KEY, value)
    await openTraffic()
    expect([CH, RE, EM].map(isOpen)).toEqual([true, true, true])
    await press(toggle(CH))
    expect(isOpen(CH)).toBe(false)
    expect(stored()).toEqual([CHAT])
  },
)

test('135 LT135.17: a read that throws leaves all open; a write that throws still folds until the window is left', async () => {
  store([CHAT])
  const real = Storage.prototype.getItem
  vi.spyOn(Storage.prototype, 'getItem').mockImplementation(function (
    this: Storage,
    key: string,
  ) {
    if (key === KEY) throw new Error('denied')
    return real.call(this, key)
  })
  vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new Error('full')
  })
  await openTraffic()
  expect(isOpen(CH)).toBe(true)
  await press(toggle(CH))
  expect(isOpen(CH)).toBe(false)
  await press(foldAll())
  await step(5000)
  expect([CH, RE, EM].map(isOpen)).toEqual([false, false, false])
})

test('135 LT135.18: a branch is as it was left after leaving the window and coming back', async () => {
  await folded()
  navigate('#/')
  await settle()
  navigate('#/traffic')
  for (let n = 0; n < 5; n++) await settle()
  expect(isOpen(CH)).toBe(false)
  expect(isOpen(RE)).toBe(true)
})

test('135 LT135.18: a branch whose last row goes and comes back, and the gateway off and on, are as left', async () => {
  let body = TWO
  let off = false
  await folded(
    {
      gatewayRoutes: () =>
        off
          ? reply(503, { key: 'gateway-unreachable', args: [] })
          : reply(200, body),
      gatewayEnabled: () =>
        reply(200, { installed: true, enabled: false, state: 'inactive' }),
    },
    EM,
  )
  body = routes(model(SWIFT, [inst()]))
  await step(5000)
  expect(block(EM).querySelector('h2 button')).toBeNull()
  body = TWO
  await step(5000)
  expect(isOpen(EM)).toBe(false)
  off = true
  await step(5000)
  expect(all('.gateway-path')).toEqual([])
  off = false
  await step(5000)
  expect(isOpen(EM)).toBe(false)
  expect(isOpen(CH)).toBe(true)
})

// ── LT135.20: strings ───────────────────────────────────────────────────

test('135 LT135.20 strings: the four new keys with the brief’s words', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  for (const key of [
    'gateway-traffic-fold-state',
    'gateway-traffic-fold-notes',
    'gateway-traffic-all-folded',
    'gateway-traffic-all-open',
  ])
    expect(file[key], key).toBe(en(key))
})
