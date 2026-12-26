// fe/src/GatewayTree132.test.tsx
// Brief 132 (fe/briefs/132-gateway-live-traffic.md), slice LT4a: the still tree
// of the live traffic window (brief 134 moved it from Settings > Gateway).
// "132 LT132.n" is the brief's criterion n. Nothing of
// LT4b (the stream, the words, the tokens per second) or LT4c (the waves).
// Geometry, the two layouts and the lines on screen are the UX check's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act, cleanup, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  navigate,
  quiet,
  reply,
  SETTINGS,
  shownText,
  startAt,
  type BffOptions,
  type SettingsBody,
} from './test/bff.ts'
import { beats, declOf, rulesOf } from './test/css.ts'
import { fakeStream, trafficEvent } from './test/stream.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  startAt('')
})

// ── Fixtures ────────────────────────────────────────────────────────────

const CHAT = '/v1/chat/completions'
const RESPONSES = '/v1/responses'
const EMBEDDINGS = '/v1/embeddings'
const MODELS = '/v1/models'

type Inst = Record<string, unknown>

const inst = (over: Inst = {}): Inst => ({
  id: '0f902a3d',
  engine: 'strata',
  label: null,
  port: 23622,
  state: 'active',
  health: 'up',
  listed: true,
  routed: true,
  startable: false,
  switching: null,
  endpoints: [CHAT],
  service: 'strata@0f902a3d',
  ...over,
})
const embedder = (over: Inst = {}) =>
  inst({
    id: '39740683',
    engine: 'llama.cpp',
    port: 23621,
    endpoints: [EMBEDDINGS],
    service: 'llama.cpp@39740683',
    ...over,
  })
const off = (over: Inst = {}) =>
  inst({ state: 'inactive', health: 'unknown', routed: false, ...over })
const model = (name: string, instances: Inst[], available = true) => ({
  name,
  available,
  instances,
})
type Model = ReturnType<typeof model>
const pathOf = (models: Model[], over: Record<string, unknown> = {}) => ({
  path: '/v1',
  endpoints: [CHAT, EMBEDDINGS, MODELS],
  answeredByGateway: [MODELS],
  models,
  ...over,
})
const routes = (...models: Model[]) => ({ paths: [pathOf(models)] })

const SWIFT = 'Swift-Qwen4-35B-A3B-Q8_K_XL'
const EMBED = 'Qwen3-Embedding-0.6B-Q8_0'
const TWO = routes(model(SWIFT, [inst()]), model(EMBED, [embedder()]))

const ON: SettingsBody = {
  ...SETTINGS,
  gateway: { installed: true, enabled: true, state: 'active' },
}

// ── Helpers ─────────────────────────────────────────────────────────────

async function open(body: unknown, options: BffOptions = {}) {
  const bff = fakeBff({
    settings: ON,
    gatewayRoutes: () => reply(200, body),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/traffic')
  return { bff, main: screen.getByRole('main') }
}

/** The page once the board is drawn. */
async function drawn(body: unknown = TWO, options: BffOptions = {}) {
  const r = await open(body, options)
  await waitFor(() =>
    expect(
      r.main.querySelector('div.gateway-board'),
      'div.gateway-board',
    ).not.toBeNull(),
  )
  return r
}

const section = () => document.querySelector<HTMLElement>('main')!
const treeOf = () => section().querySelector<HTMLElement>('div.gateway-tree')!
const text = (el: Element | null | undefined) =>
  el?.textContent?.replace(/\s+/g, ' ').trim() ?? ''
const blocks = () =>
  Array.from(section().querySelectorAll<HTMLElement>('div.gateway-path'))
const headings = () => blocks().map((b) => text(b.querySelector('h2')))
const block = (heading: string) =>
  blocks().find((b) => text(b.querySelector('h2')) === heading)!
const leavesIn = (el: Element) =>
  Array.from(el.querySelectorAll<HTMLElement>('li.gateway-leaf'))
const nameOf = (leaf: Element) =>
  leaf.querySelector('.gateway-leaf-name')?.textContent
const hrefOf = (leaf: Element) => leaf.querySelector('a')?.getAttribute('href')
const stateOf = (leaf: Element) =>
  leaf.querySelector<HTMLElement>('.gateway-leaf-state')!
const reasonOf = (leaf: Element) =>
  leaf.querySelector('.gateway-routes-reason')?.textContent ?? null
const leafOf = (heading: string, name: string) =>
  leavesIn(block(heading)).find((l) => nameOf(l) === name)!
const after = (a: Node, b: Node) =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING)

// ── LT132.1: data ───────────────────────────────────────────────────────

test.each<[string, unknown]>([
  ['missing', undefined],
  ['null', null],
  ['an empty list', []],
  ['a text', CHAT],
  ['a list holding a number', [CHAT, 1]],
])(
  '132 LT132.1, LT132.5: endpoints %s: the answer is still good and the model stands once, under Paths not known',
  async (_, endpoints) => {
    await drawn(routes(model(SWIFT, [inst({ endpoints })])))
    const last = blocks().at(-1)!
    expect(text(last.querySelector('h2'))).toBe(
      en('gateway-traffic-unknown-paths'),
    )
    expect(leavesIn(section())).toHaveLength(1)
    expect(leavesIn(last).map(nameOf)).toEqual([SWIFT])
  },
)

test.each<[string, unknown]>([
  ['missing', undefined],
  ['null', null],
  ['a number', 5],
])(
  '132 LT132.1, LT132.6: service %s: the answer is still good, the row has its link and no service',
  async (_, service) => {
    await drawn(routes(model(SWIFT, [inst({ service })])))
    const who = leafOf('/chat/completions', SWIFT).querySelector(
      '.gateway-leaf-who',
    )!
    expect(who.querySelector('a')).not.toBeNull()
    expect(who.querySelector('.mono')).toBeNull()
    expect(shownText(who).replace(/\s+/g, ' ').trim()).toBe(
      en('instance-name-auto', 'strata', '23622'),
    )
  },
)

test('132 LT132.1, LT132.3: a path with no answeredByGateway has no gateway row', async () => {
  await drawn({
    paths: [pathOf([model(SWIFT, [inst()])], { answeredByGateway: undefined })],
  })
  expect(section().textContent).not.toContain(en('gateway-traffic-self'))
  expect(block('/models').querySelector('ul, li')).toBeNull()
})

// ── LT132.2: the frame ──────────────────────────────────────────────────

test('132 LT132.2 (as 134 LT134.9): in the box, one div.gateway-board holding one div.gateway-tree: the hidden svg, Clients, Gateway with the path, then one div.gateway-path per endpoint', async () => {
  await drawn()
  const board = section().querySelector('div.gateway-board')!
  expect(board.closest('div#gateway-routes.traffic-box')).not.toBeNull()
  expect(section().querySelectorAll('.gateway-board')).toHaveLength(1)
  expect(board.children).toHaveLength(1)
  const tree = board.firstElementChild!
  expect(tree.matches('div.gateway-tree')).toBe(true)
  const [svg, clients, gateway, ...rest] = Array.from(tree.children)
  expect(svg!.localName).toBe('svg')
  expect(svg!.namespaceURI).toBe('http://www.w3.org/2000/svg')
  expect(svg!.getAttribute('class')).toBe('gateway-lines')
  expect(svg!.getAttribute('aria-hidden')).toBe('true')
  expect(svg!.getAttribute('focusable')).toBe('false')
  expect(clients!.matches('div.gateway-node')).toBe(true)
  expect(text(clients)).toBe(en('gateway-traffic-clients'))
  expect(gateway!.matches('div.gateway-node')).toBe(true)
  expect(text(gateway)).toContain(en('settings-gateway-title'))
  expect(gateway!.querySelector('code')?.textContent).toBe('/v1')
  expect(rest).toHaveLength(3)
  expect(rest.every((e) => e.matches('div.gateway-path'))).toBe(true)
})

test('132 LT132.2, LT132.3: the endpoints in the answer order, the path prefix cut; one not under the path shown whole', async () => {
  await drawn({
    paths: [
      pathOf([model(SWIFT, [inst()])], {
        endpoints: ['/v1/zeta', '/v1beta', '/other/b', '/v1/alpha'],
      }),
    ],
  })
  expect(headings().slice(0, 4)).toEqual([
    '/zeta',
    '/v1beta',
    '/other/b',
    '/alpha',
  ])
})

test('132 LT132.2: no model on any path: the one empty Message of the window, no h2 and no board', async () => {
  const { bff } = await open({ paths: [pathOf([])] })
  await waitFor(() =>
    expect(section().querySelector('#gateway-routes-message')).not.toBeNull(),
  )
  await quiet(bff)
  expect(section().querySelectorAll('.gateway-routes-empty')).toHaveLength(1)
  expect(section().querySelector('.gateway-board')).toBeNull()
  expect(section().querySelector('h2')).toBeNull()
})

// ── LT132.3: a path ─────────────────────────────────────────────────────

test('132 LT132.3: a path holds a node with an h2 in a code (134 LT134.10), and a list named by that h2 with the rows', async () => {
  await drawn()
  const path = block('/chat/completions')
  const h3 = path.querySelector('h2')!
  expect(
    h3.closest('.gateway-node'),
    'the h3 is in the path node',
  ).not.toBeNull()
  expect(h3.querySelector('code')?.textContent).toBe('/chat/completions')
  expect(h3.id).not.toBe('')
  const ul = path.querySelector('ul')!
  expect(ul.getAttribute('role')).toBe('list')
  expect(ul.getAttribute('aria-labelledby')).toBe(h3.id)
  expect(leavesIn(ul).map(nameOf)).toEqual([SWIFT])
})

test('132 LT132.3: a path the gateway answers holds one item, with no link and no state', async () => {
  await drawn()
  const items = block('/models').querySelectorAll('li')
  expect(items).toHaveLength(1)
  expect(text(items[0])).toBe(en('gateway-traffic-self'))
  expect(items[0]!.querySelector('a, .shape')).toBeNull()
})

test('132 LT132.3: a path no instance has shows its node only, as a folded one (user, 2026-12-25)', async () => {
  // The numbers are held back, so that both sides of their arrival are read.
  const stream = fakeStream()
  await drawn(routes(model(SWIFT, [inst()])), {
    gatewayTraffic: (init) => stream.respond(init),
  })
  const empty = block('/embeddings')
  const alone = (tags: string[], words: string) => {
    expect([...empty.children].map((e) => e.className)).toEqual([
      'gateway-node',
    ])
    expect(
      [...empty.firstElementChild!.children].map((e) => e.tagName),
    ).toEqual(tags)
    expect(text(empty)).toBe(words)
  }
  alone(['H2'], '/embeddings')
  act(() => stream.send(trafficEvent({ traffic: [], engines: [] })))
  await waitFor(() =>
    expect(empty.querySelector('.gateway-serving')).not.toBeNull(),
  )
  // The live count is the node's own, as on every path.
  alone(['H2', 'SPAN'], `/embeddings${en('gateway-traffic-serving', '0')}`)
})

// ── LT132.4: which rows ─────────────────────────────────────────────────

test('132 LT132.4: a row per model and instance whose endpoints hold the path: models by name, instances in the answer order', async () => {
  const both = [CHAT, RESPONSES]
  await drawn({
    paths: [
      pathOf(
        [
          model('model-10', [inst({ id: 'bb', endpoints: both })]),
          model('Model-2', [
            inst({ id: 'zz', endpoints: both }),
            inst({ id: 'aa', endpoints: [RESPONSES] }),
            inst({ id: 'mm', endpoints: [CHAT] }),
          ]),
        ],
        { endpoints: [CHAT, RESPONSES] },
      ),
    ],
  })
  const rows = (h: string) =>
    leavesIn(block(h)).map((l) => `${nameOf(l)} ${hrefOf(l)}`)
  expect(rows('/chat/completions')).toEqual([
    'Model-2 #/instances/zz',
    'Model-2 #/instances/mm',
    'model-10 #/instances/bb',
  ])
  expect(rows('/responses')).toEqual([
    'Model-2 #/instances/zz',
    'Model-2 #/instances/aa',
    'model-10 #/instances/bb',
  ])
})

test('132 LT132.4: two engines serving one name stand each under its own path', async () => {
  await drawn(
    routes(
      model('same', [
        inst({ id: 'aa', endpoints: [CHAT] }),
        embedder({ id: 'aa', endpoints: [EMBEDDINGS] }),
      ]),
    ),
  )
  expect(leavesIn(block('/chat/completions'))).toHaveLength(1)
  expect(leavesIn(block('/embeddings'))).toHaveLength(1)
  expect(
    text(
      leafOf('/embeddings', 'same').querySelector('.gateway-leaf-who .mono'),
    ),
  ).toBe('llama.cpp@39740683')
})

// ── LT132.5: paths not known ────────────────────────────────────────────

test('132 LT132.5: rows with no known path stand once in a last block, with its h2 (no code) and the hint, never under a path', async () => {
  await drawn(
    routes(
      model(SWIFT, [inst()]),
      model('old-one', [inst({ id: 'aa', endpoints: null })]),
    ),
  )
  expect(headings()).toEqual([
    '/chat/completions',
    '/embeddings',
    '/models',
    en('gateway-traffic-unknown-paths'),
  ])
  const last = blocks().at(-1)!
  expect(treeOf().lastElementChild).toBe(last)
  const h3 = last.querySelector('h2')!
  expect(h3.querySelector('code')).toBeNull()
  const hint = last.querySelector('p.muted')!
  expect(text(hint)).toBe(en('gateway-traffic-unknown-paths-hint'))
  expect(after(h3, hint)).toBe(true)
  expect(last.querySelector('ul')!.getAttribute('aria-labelledby')).toBe(h3.id)
  expect(leavesIn(last).map(nameOf)).toEqual(['old-one'])
  expect(
    leavesIn(section()).filter((l) => nameOf(l) === 'old-one'),
  ).toHaveLength(1)
})

test('132 LT132.5: with every path known there is no such block', async () => {
  await drawn()
  expect(headings()).toEqual(['/chat/completions', '/embeddings', '/models'])
  expect(section().textContent).not.toContain(
    en('gateway-traffic-unknown-paths'),
  )
})

// ── LT132.6: a row ──────────────────────────────────────────────────────

test('132 LT132.6: name, state, who, reason, in that order; who is the link to the instance and its service', async () => {
  await drawn(
    routes(
      model(SWIFT, [
        inst({ label: 'Coding assistant', routed: false, listed: false }),
      ]),
    ),
  )
  const leaf = leafOf('/chat/completions', SWIFT)
  const known = [
    'gateway-leaf-name',
    'gateway-leaf-state',
    'gateway-leaf-who',
    'gateway-routes-reason',
  ]
  expect(
    Array.from(leaf.children)
      .map((c) => known.find((k) => c.classList.contains(k)))
      .filter((k) => k !== undefined),
  ).toEqual(known)
  const name = leaf.querySelector('.gateway-leaf-name')!
  expect(name.tagName).toBe('SPAN')
  expect(name.classList.contains('mono')).toBe(true)
  expect(name.textContent).toBe(SWIFT)
  const who = leaf.querySelector('.gateway-leaf-who')!
  const link = who.querySelector('a')!
  expect(link.getAttribute('href')).toBe('#/instances/0f902a3d')
  expect(shownText(link).trim()).toBe('Coding assistant')
  const service = who.querySelector('span.mono.muted')!
  expect(service.textContent).toBe('strata@0f902a3d')
  expect(after(link, service)).toBe(true)
  // The service begins with the engine: the engine's word goes (GS111.7).
  expect(who.textContent).not.toContain(en('engine-name-strata'))
  expect(reasonOf(leaf)).toBe(en('gateway-routes-not-listed'))
})

test('132 LT132.6: no reason, no reason element; an unlabelled instance is named engine :port', async () => {
  await drawn()
  const leaf = leafOf('/chat/completions', SWIFT)
  expect(leaf.querySelector('.gateway-routes-reason')).toBeNull()
  expect(shownText(leaf.querySelector('a')!).trim()).toBe(
    en('instance-name-auto', 'strata', '23622'),
  )
})

/** The selector list's members: a comma inside parentheses, as in
 * `:not(a, b)`, separates nothing. */
function topParts(selector: string): string[] {
  const out = ['']
  let depth = 0
  for (const c of selector) {
    if (c === '(') depth++
    else if (c === ')') depth--
    if (c === ',' && depth === 0) out.push('')
    else out[out.length - 1] += c
  }
  return out.map((p) => p.trim())
}

// ── LT132.7, LT132.8: the state and the reason ──────────────────────────

const onRequest = (el: HTMLElement) =>
  el.matches('[data-word="on-request"]') ||
  el.querySelector('[data-word="on-request"]') !== null

test('132 LT132.7, LT132.8: stopped and startable reads On request with a hollow circle in --success, and no "A request starts it"', async () => {
  await drawn(routes(model(SWIFT, [off({ startable: true })])))
  const leaf = leafOf('/chat/completions', SWIFT)
  const state = stateOf(leaf)
  expect(text(state)).toBe(en('gateway-routes-on-request'))
  expect(onRequest(state)).toBe(true)
  const shape = state.querySelector('.shape')!
  expect(shape.getAttribute('aria-hidden')).toBe('true')
  for (const filled of ['shape-running', 'shape-changing', 'shape-failed'])
    expect(shape.classList.contains(filled)).toBe(false)
  const green = rulesOf(CSS()).filter(
    (r) => !r.inAt && r.body.includes('var(--success)'),
  )
  expect(
    green.some((r) =>
      topParts(r.selector).some(
        (p) =>
          !p.includes('::') &&
          (shape.matches(p) || shape.parentElement!.matches(p)),
      ),
    ),
    'a --success rule reaching the shape or its word',
  ).toBe(true)
  expect(reasonOf(leaf)).toBeNull()
  expect(section().textContent).not.toContain(en('gateway-routes-startable'))
})

test('132 LT132.7, LT132.8: a failed instance a request starts reads Failed and keeps "A request starts it"', async () => {
  await drawn(routes(model(SWIFT, [off({ state: 'failed', startable: true })])))
  const leaf = leafOf('/chat/completions', SWIFT)
  expect(text(stateOf(leaf))).toBe(en('instance-state-failed'))
  expect(onRequest(stateOf(leaf))).toBe(false)
  expect(reasonOf(leaf)).toBe(en('gateway-routes-startable'))
})

test.each<[string, Inst, string, string]>([
  ['running', inst(), 'instance-state-active', 'shape-running'],
  ['stopped, not startable', off(), 'instance-state-inactive', 'shape-stopped'],
  [
    'stopped, startable and in a switch',
    off({
      startable: true,
      switching: { phase: 'starting', target: '0f902a3d', stopping: [] },
    }),
    'instance-state-inactive',
    'shape-stopped',
  ],
])(
  '132 LT132.7: %s: the state shape and its word',
  async (_, i, key, shape) => {
    await drawn(routes(model(SWIFT, [i])))
    const state = stateOf(leafOf('/chat/completions', SWIFT))
    expect(text(state)).toBe(en(key))
    expect(onRequest(state)).toBe(false)
    expect(state.querySelector(`.shape.${shape}`)).not.toBeNull()
  },
)

// ── LT132.9: the lines ──────────────────────────────────────────────────

const lines = () =>
  Array.from(treeOf().querySelectorAll('svg.gateway-lines path.gateway-line'))

type Rect = { x: number; y: number; width: number; height: number }
const rect = (x: number, y: number, width: number, height: number): Rect => ({
  x,
  y,
  width,
  height,
})

/** jsdom draws no boxes: Clients, a path node and a row are given theirs, all
 * else is at the origin. `rowY` moves every row. */
function boxes(rowY: () => number) {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      let b = rect(0, 0, 0, 0)
      if (this.matches('li.gateway-leaf')) b = rect(128, rowY(), 600, 64)
      else if (this.closest('.gateway-path') && this.matches('.gateway-node'))
        b = rect(76, 200, 160, 40)
      else if (this.matches('.gateway-tree > .gateway-node:nth-child(2)'))
        b = rect(24, 24, 100, 44)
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

const ONE = {
  paths: [
    pathOf([model(SWIFT, [inst()])], {
      endpoints: [CHAT],
      answeredByGateway: [],
    }),
  ],
}
/** The x and y a `d` ends at (the last two numbers). */
const end = (p: Element) =>
  (p.getAttribute('d')?.match(/-?\d+(\.\d+)?/g) ?? []).slice(-2).map(Number)

test('132 LT132.9: one path.gateway-line per path node and per row, drawn once without ResizeObserver, no inline style', async () => {
  boxes(() => 260)
  await drawn(ONE)
  await waitFor(() =>
    expect(lines().map(end).sort()).toEqual(
      [
        [128, 292],
        [76, 220],
      ].sort(),
    ),
  )
  for (const p of lines()) {
    expect(p.namespaceURI).toBe('http://www.w3.org/2000/svg')
    expect(p.getAttribute('d')).toMatch(/^M/)
  }
  expect(section().querySelector('.gateway-board [style]')).toBeNull()
})

test('132 LT132.9: with three paths, two rows and the gateway itself, six lines: none to "No model answers here."', async () => {
  await drawn(routes(model(SWIFT, [inst()]), model('other', [inst()])))
  await waitFor(() => expect(lines()).toHaveLength(6))
})

test('132 LT132.9: a size change the ResizeObserver reports draws the lines again', async () => {
  const observers: { cb: () => void; targets: Element[] }[] = []
  vi.stubGlobal(
    'ResizeObserver',
    class {
      entry: { cb: () => void; targets: Element[] }
      constructor(cb: () => void) {
        this.entry = { cb, targets: [] }
        observers.push(this.entry)
      }
      observe(t: Element) {
        this.entry.targets.push(t)
      }
      unobserve() {}
      disconnect() {
        this.entry.targets = []
      }
    },
  )
  let y = 260
  boxes(() => y)
  await drawn(ONE)
  await waitFor(() => expect(lines().map(end)).toContainEqual([128, 292]))
  y = 360
  const mine = observers.filter((o) => o.targets.includes(treeOf()))
  expect(mine.length, 'the tree is observed').toBeGreaterThan(0)
  act(() => mine.forEach((o) => o.cb()))
  await waitFor(() => expect(lines().map(end)).toContainEqual([128, 392]))
})

// ── LT132.10: the sheet ─────────────────────────────────────────────────

function CSS() {
  return readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
}

/** The value of `prop` from the top-level rules that reach `el`. */
function styled(el: Element, prop: string): string | undefined {
  let value: string | undefined
  for (const r of rulesOf(CSS()))
    if (
      !r.inAt &&
      topParts(r.selector).some((p) => !p.includes('::') && el.matches(p))
    )
      value = declOf(r.body, prop) ?? value
  return value
}

/** The body of the at-rule that opens with `opening`. */
function atBlock(opening: RegExp): string {
  const css = CSS().replace(/\/\*[\s\S]*?\*\//g, '')
  const m = opening.exec(css)
  if (m === null) return ''
  const from = css.indexOf('{', m.index)
  let depth = 0
  for (let i = from; i < css.length; i++) {
    if (css[i] === '{') depth++
    else if (css[i] === '}' && --depth === 0) return css.slice(from + 1, i)
  }
  return ''
}

const worded = () =>
  routes(model(SWIFT, [inst({ label: 'Coder', routed: false, listed: false })]))

test('132 LT132.10: the board is a size container with no lift of its own (134 LT134.10); the row is the four-column grid, who in column 1 so the speed has columns 2 to the end, the reason across', async () => {
  await drawn(worded())
  const board = section().querySelector('.gateway-board')!
  expect(styled(board, 'container-type')).toBe('inline-size')
  for (const prop of ['box-shadow', 'border', 'border-radius', 'margin-top'])
    expect([undefined, '0', 'none'], prop).toContain(styled(board, prop))
  const leaf = leafOf('/chat/completions', SWIFT)
  expect(styled(leaf, 'display')).toBe('grid')
  expect(styled(leaf, 'grid-template-columns')).toBe(
    // The chips' column as the design review of brief 134 widens it.
    'minmax(0, 1fr) 6rem 12.75rem 4.75rem',
  )
  const gap = styled(leaf, 'column-gap') ?? styled(leaf, 'gap') ?? ''
  expect(gap.split(/\s+/).at(-1)).toBe('10px')
  expect(
    styled(leaf.querySelector('.gateway-leaf-who')!, 'grid-column'),
  ).toMatch(/^1(\s*\/\s*2)?$/)
  expect(
    styled(leaf.querySelector('.gateway-routes-reason')!, 'grid-column'),
  ).toMatch(/^1\s*\/\s*-1$/)
})

test('132 LT132.10: name, service, link, path code and reason shrink and break anywhere; the link keeps 24 px', async () => {
  await drawn(worded())
  const leaf = leafOf('/chat/completions', SWIFT)
  for (const [what, el] of [
    ['the name', leaf.querySelector('.gateway-leaf-name')!],
    ['the service', leaf.querySelector('.gateway-leaf-who .mono')!],
    ['the link', leaf.querySelector('a')!],
    ['the path code', block('/chat/completions').querySelector('h2 code')!],
    ['the reason', leaf.querySelector('.gateway-routes-reason')!],
  ] as const) {
    expect(styled(el, 'overflow-wrap'), what).toBe('anywhere')
    expect(styled(el, 'min-width'), what).toBe('0')
  }
  expect(styled(leaf.querySelector('a')!, 'min-height')).toBe('24px')
})

test('132 LT132.10: under 45rem of the board the row is a wrapping flex, by a container query', () => {
  const narrow = rulesOf(atBlock(/@container[^{]*\(\s*width\s*<\s*45rem\s*\)/))
  const rule = (cls: string) =>
    narrow
      .filter((r) =>
        topParts(r.selector).some((p) => new RegExp(`\\.${cls}$`).test(p)),
      )
      .map((r) => r.body)
      .join(';')
  expect(declOf(rule('gateway-leaf'), 'display')).toBe('flex')
  expect(declOf(rule('gateway-leaf'), 'flex-wrap')).toBe('wrap')
  expect(declOf(rule('gateway-leaf-name'), 'flex')).toBe('1 1 50%')
})

test('132 LT132.10: in forced colours the lines are CanvasText', async () => {
  await drawn()
  await waitFor(() => expect(lines().length).toBeGreaterThan(0))
  const css = CSS().replace(/\/\*[\s\S]*?\*\//g, '')
  const forced: string[] = []
  const re = /@media \(forced-colors: active\)\s*\{/g
  for (let m = re.exec(css); m !== null; m = re.exec(css)) {
    let depth = 1
    let i = re.lastIndex
    for (; i < css.length && depth > 0; i++)
      if (css[i] === '{') depth++
      else if (css[i] === '}') depth--
    forced.push(css.slice(re.lastIndex, i - 1))
  }
  const line = lines()[0]!
  expect(
    forced
      .flatMap((b) => rulesOf(b))
      .some(
        (r) =>
          declOf(r.body, 'stroke')?.toLowerCase() === 'canvastext' &&
          topParts(r.selector).some(
            (p) => !p.includes('::') && line.matches(p),
          ),
      ),
  ).toBe(true)
})

test('132 LT132.10: the rules of the old list leave the sheet', () => {
  const selectors = rulesOf(CSS()).map((r) => r.selector)
  expect(
    selectors.filter((s) =>
      /\.gateway-routes(-head|-available|-path|-instances|-endpoints)?(?![-\w])/.test(
        s,
      ),
    ),
  ).toEqual([])
})

// ── LT132.4, LT132.11: an answer after the first ────────────────────────

async function settle() {
  await act(async () => {
    await new Promise((resolve) => setImmediate(resolve))
  })
}

async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(500, left))
    })
    await settle()
  }
}

/** The page on a fake clock; the route answers `seq` in turn. */
async function live(...seq: unknown[]) {
  let i = 0
  const bff = fakeBff({
    settings: ON,
    gatewayRoutes: () => reply(200, seq[Math.min(i++, seq.length - 1)]),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
      'requestAnimationFrame',
      'cancelAnimationFrame',
    ],
  })
  navigate('#/traffic')
  for (let n = 0; n < 10; n++) await settle()
  expect(section().querySelector('.gateway-tree'), 'the tree').not.toBeNull()
}

const BOTH = [CHAT, RESPONSES]
const twoPaths = (i: Inst, more: Model[] = []) => ({
  paths: [pathOf([model(SWIFT, [i]), ...more], { endpoints: BOTH })],
})

test('132 LT132.4: an answer that changes nothing keeps every element; a new row is added and drawn', async () => {
  const one = twoPaths(inst({ endpoints: BOTH }))
  await live(
    one,
    structuredClone(one),
    twoPaths(inst({ endpoints: BOTH }), [model('new', [inst()])]),
  )
  const before = [...blocks(), ...leavesIn(section()), ...lines()]
  await step(5000)
  const same = [...blocks(), ...leavesIn(section()), ...lines()]
  expect(same).toHaveLength(before.length)
  same.forEach((el, k) => expect(el).toBe(before[k]))
  const swift = leafOf('/chat/completions', SWIFT)
  await step(5000)
  expect(leafOf('/chat/completions', SWIFT)).toBe(swift)
  expect(leavesIn(block('/chat/completions')).map(nameOf)).toContain('new')
  await step(500)
  expect(lines()).toHaveLength(blocks().length + leavesIn(section()).length)
})

test('132 LT132.11: the focused row leaves its path while the model and instance stay on another: the focus goes to the h1', async () => {
  await live(
    twoPaths(inst({ endpoints: BOTH })),
    twoPaths(inst({ endpoints: [RESPONSES] })),
  )
  const link = leafOf('/chat/completions', SWIFT).querySelector('a')!
  act(() => link.focus())
  await step(5000)
  expect(document.activeElement).toBe(section().querySelector('h1'))
})

test('132 LT132.11: the focused row stays while another path loses it: nothing moves', async () => {
  await live(
    twoPaths(inst({ endpoints: BOTH })),
    twoPaths(inst({ endpoints: [RESPONSES] })),
  )
  const link = leafOf('/responses', SWIFT).querySelector('a')!
  act(() => link.focus())
  await step(5000)
  expect(leavesIn(section())).toHaveLength(1)
  expect(document.activeElement).toBe(link)
})

test('132 LT132.11: the focused row under Paths not known that moves to a path loses the focus to the h1', async () => {
  await live(
    twoPaths(inst({ endpoints: null })),
    twoPaths(inst({ endpoints: [CHAT] })),
  )
  const link = leafOf(en('gateway-traffic-unknown-paths'), SWIFT).querySelector(
    'a',
  )!
  act(() => link.focus())
  await step(5000)
  expect(document.activeElement).toBe(section().querySelector('h1'))
})

test('132 LT132.11 (as 134 LT134.19): Tab: Live updates, Animation, the box, then the links in reading order', async () => {
  const { main } = await drawn()
  const all = Array.from(
    main.querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"])',
    ),
  )
  // 135 LT135.7: Collapse all first, and each path's button among the links.
  expect(all.slice(0, 4).map((e) => e.id)).toEqual([
    'gateway-traffic-fold',
    'gateway-routes-live',
    'gateway-traffic-animation',
    'gateway-routes',
  ])
  expect(all.slice(4).some((e) => e.matches('h2 > button'))).toBe(true)
  expect(
    all
      .slice(4)
      .filter((e) => e.matches('a'))
      .map((a) => a.getAttribute('href')),
  ).toEqual(['#/instances/0f902a3d', '#/instances/39740683'])
})

// ── Strings (section 6) ─────────────────────────────────────────────────

test('132 strings: the LT4a keys with the brief words, the four old ones and the intro gone', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  const want: Record<string, string> = {
    'gateway-routes-title': 'Gateway live traffic',
    'gateway-traffic-clients': 'Clients',
    'gateway-traffic-self': 'The gateway itself',
    'gateway-traffic-unknown-paths': 'Paths not known',
    'gateway-traffic-unknown-paths-hint':
      'The gateway does not say which paths these models answer.',
  }
  const got = Object.fromEntries(Object.keys(want).map((k) => [k, file[k]]))
  expect(got).toEqual(want)
  for (const k of [
    'endpoints',
    'available',
    'unavailable',
    'served-by',
    'intro',
  ])
    expect(Object.keys(file)).not.toContain(`gateway-routes-${k}`)
})

// ── LT132.9 (LT4a review): lines removed, cleanup, one draw a frame ─────

test('132 LT132.9: a row that leaves takes its line with it', async () => {
  await live(
    twoPaths(inst({ endpoints: BOTH }), [model('gone', [inst()])]),
    twoPaths(inst({ endpoints: BOTH })),
  )
  const count = () => blocks().length + leavesIn(section()).length
  expect(leavesIn(section())).toHaveLength(3)
  expect(lines()).toHaveLength(count())
  await step(5000)
  expect(leavesIn(section())).toHaveLength(2)
  expect(lines()).toHaveLength(count())
})

/** The page drawn under a ResizeObserver the test fires, and a frame clock it
 * runs: `resize` reports a change of the tree, `frames` are those asked for
 * since, `cancelled` the handles given back. */
async function observed() {
  const observers: { cb: () => void; targets: Element[] }[] = []
  vi.stubGlobal(
    'ResizeObserver',
    class {
      entry: { cb: () => void; targets: Element[] }
      constructor(cb: () => void) {
        this.entry = { cb, targets: [] }
        observers.push(this.entry)
      }
      observe(t: Element) {
        this.entry.targets.push(t)
      }
      unobserve() {}
      disconnect() {
        this.entry.targets = []
      }
    },
  )
  const { bff } = await drawn()
  await quiet(bff)
  const tree = treeOf()
  const mine = observers.filter((o) => o.targets.includes(tree))
  expect(mine, 'the tree is observed').toHaveLength(1)
  const frames: FrameRequestCallback[] = []
  const cancelled: number[] = []
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) =>
    frames.push(cb),
  )
  vi.stubGlobal('cancelAnimationFrame', (id: number) => cancelled.push(id))
  return {
    frames,
    cancelled,
    resize: () => act(() => mine[0]!.cb()),
    targets: () => mine[0]!.targets,
  }
}

test('132 LT132.9: several size changes before a frame ask for one draw, and the next change for another', async () => {
  const { frames, resize } = await observed()
  resize()
  resize()
  resize()
  expect(frames).toHaveLength(1)
  act(() => frames[0]!(0))
  resize()
  expect(frames).toHaveLength(2)
})

test('132 LT132.9: leaving the page disconnects the observer and cancels the frame asked for', async () => {
  const { frames, cancelled, resize, targets } = await observed()
  resize()
  expect(frames).toHaveLength(1)
  cleanup()
  expect(targets(), 'disconnected').toEqual([])
  expect(cancelled).toContain(1)
})

// ── The design review of LT4a and LT4b ──────────────────────────────────

/** The sheet with the blocks of the at-rules `opening` names read in place,
 * the other at-rules dropped. */
function sheetUnder(opening?: RegExp): string {
  const css = CSS().replace(/\/\*[\s\S]*?\*\//g, '')
  let out = ''
  let i = 0
  while (i < css.length) {
    const at = css.indexOf('@', i)
    if (at < 0) return out + css.slice(i)
    const from = css.indexOf('{', at)
    let depth = 1
    let to = from + 1
    for (; to < css.length && depth > 0; to++)
      if (css[to] === '{') depth++
      else if (css[to] === '}') depth--
    out += css.slice(i, at)
    if (opening?.test(css.slice(at, from))) out += css.slice(from + 1, to - 1)
    i = to
  }
  return out
}

/** The value the cascade gives `el` among the properties `props` (a shorthand
 * and its longhands): the highest specificity, then the last in the sheet. */
function winner(el: Element, props: string[], opening?: RegExp) {
  let best: { selector: string; value: string } | undefined
  for (const r of rulesOf(sheetUnder(opening)))
    for (const part of topParts(r.selector)) {
      if (part.includes('::') || !el.matches(part)) continue
      for (const prop of props) {
        const value = declOf(r.body, prop)
        if (value !== undefined && !(best && beats(best.selector, part)))
          best = { selector: part, value }
      }
    }
  return best?.value
}

test('132 LT132.5 (design review M3): while there is a Paths not known block, a path with no rows shows its node only', async () => {
  await drawn(
    routes(
      model(SWIFT, [inst()]),
      model('old-one', [inst({ id: 'aa', endpoints: null })]),
    ),
  )
  const empty = block('/embeddings')
  expect(empty.querySelector('.gateway-node h2')).not.toBeNull()
  expect(empty.querySelector('ul, li')).toBeNull()
  // The paths that hold something keep their list.
  expect(leavesIn(block('/chat/completions'))).toHaveLength(1)
  expect(text(block('/models').querySelector('li'))).toBe(
    en('gateway-traffic-self'),
  )
})

test('132 LT132.9 (design review M4): a line ends at "The gateway itself" under /models', async () => {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      const self =
        this.matches('.gateway-path li') &&
        this.textContent === en('gateway-traffic-self')
      const b = self ? rect(128, 400, 200, 40) : rect(0, 0, 0, 0)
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
  await drawn()
  await waitFor(() => expect(lines().map(end)).toContainEqual([128, 420]))
})

test('132 LT132.10 (design review M4): the tree code is mono at weight 400', async () => {
  await drawn()
  for (const code of [
    block('/chat/completions').querySelector('h2 code')!,
    treeOf().querySelector(':scope > .gateway-node code')!,
  ]) {
    expect(winner(code, ['font-family'])).toBe('var(--mono)')
    expect(winner(code, ['font-weight'])).toBe('400')
  }
})

test('132 LT132.22 (design review M4): the tokens-per-second note is small', async () => {
  await drawn()
  const note = Array.from(section().querySelectorAll('p')).find(
    (p) => p.textContent === en('gateway-traffic-note-speed'),
  )!
  expect(winner(note, ['font-size'])).toBe('var(--fs-sm)')
})

test('132 LT132.10 (design review M5): in forced colours a waiting line takes the forced colour too', async () => {
  await drawn()
  await waitFor(() => expect(lines().length).toBeGreaterThan(0))
  const line = lines()[0]!
  line.setAttribute('data-state', 'waiting')
  // Without forced colours it is the warning one.
  expect(winner(line, ['stroke'])).toBe('var(--warning)')
  expect(winner(line, ['stroke'], /forced-colors/)?.toLowerCase()).toBe(
    'canvastext',
  )
})

test("132 LT132.3 (design review A3): the gateway's own item has its box", async () => {
  await drawn(routes(model(SWIFT, [inst()])))
  const self = block('/models').querySelector('li')!
  expect(winner(self, ['border'])).toContain('solid')
})

test('132 LT132.20 (design review A4): under 45rem a row with a reason and no figure has no empty speed line', async () => {
  await drawn(worded())
  const speed = leafOf('/chat/completions', SWIFT).querySelector(
    '.gateway-leaf-speed',
  )!
  expect(speed.textContent).toBe('')
  const narrow = () => winner(speed, ['display'], /@container[^{]*45rem/)
  expect(narrow()).toBe('none')
  speed.textContent = 'a figure'
  expect(narrow(), 'with a figure it shows').not.toBe('none')
})
