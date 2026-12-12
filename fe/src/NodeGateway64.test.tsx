// fe/src/NodeGateway64.test.tsx
// Brief 64 slice LO1 (fe/briefs/64-small-leftovers.md, section A, criteria 64
// LO.1 to LO.5): the node page's Gateway row, read from GET /api/gateway/enabled
// at each arrival and at each Read again, in parallel with GET /api/node. The
// Copy this page line (64 LO.6) is pinned in CopyFacts17f.test.tsx.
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
import {
  deferred,
  en,
  fakeBff,
  held,
  METRICS,
  navigate,
  NODE,
  quiet,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const GATEWAY = '/api/gateway/enabled'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  startAt('')
})

/** The answer of an installed gateway in `state`. */
function installed(state: string): Response {
  return reply(200, { installed: true, enabled: false, state })
}

/**
 * The app signed in at `#/`, its nav read landed (the nav's read is the fake's
 * first, 62 GE.1), then the node page at `#/node`. `pageReads` counts the
 * page's gateway reads since its arrival.
 */
async function openNode(options: BffOptions = {}) {
  const bff = fakeBff({ node: NODE, ...options })
  render(<App />)
  await waitFor(() =>
    expect(bff.to('GET', GATEWAY), 'the nav read').toHaveLength(1),
  )
  const base = bff.to('GET', GATEWAY).length
  navigate('#/node')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('nav-this-node'),
  })
  return {
    bff,
    main,
    pageReads: () => bff.to('GET', GATEWAY).length - base,
  }
}

/** The page has its read: the h2 over the engines is on screen. */
async function settled(main: HTMLElement): Promise<void> {
  await within(main).findByRole('heading', {
    level: 2,
    name: en('node-engines'),
  })
}

/** The host list (the first dl of the page): its last term and the value
 * after it. */
function gatewayRow(main: HTMLElement): {
  term: string | null
  dd: Element | null
} {
  const list = main.querySelector('dl.assets')
  const dts = Array.from(list?.querySelectorAll(':scope > dt') ?? [])
  const dt = dts[dts.length - 1] ?? null
  return {
    term: dt?.textContent?.trim() ?? null,
    dd: dt?.nextElementSibling ?? null,
  }
}

/** The page's Read again button (the header's). */
function readAgain(main: HTMLElement): HTMLElement {
  return within(main).getAllByRole('button', { name: en('read-again') })[0]!
}

// ── 64 LO.1: the reads ─────────────────────────────────────────────────────

test('64 LO.1: arriving at #/node sends one GET /api/gateway/enabled in parallel with GET /api/node: both are sent before either answers', async () => {
  const node = held()
  const gateway = held()
  const bff = fakeBff({ node: node.answer, gatewayEnabled: gateway.answer })
  render(<App />)
  await waitFor(() => expect(bff.to('GET', GATEWAY)).toHaveLength(1))
  navigate('#/node')
  await waitFor(() => expect(bff.to('GET', '/api/node')).toHaveLength(1))
  await waitFor(() => expect(bff.to('GET', GATEWAY)).toHaveLength(2))
  node.resolve(reply(200, NODE))
  gateway.resolve(installed('active'))
  await settled(screen.getByRole('main'))
  expect(gatewayRow(screen.getByRole('main')).term).toBe(en('node-gateway'))
})

test('64 LO.1: each arrival at #/node reads the gateway again: leaving and coming back sends one more read', async () => {
  const { bff, main, pageReads } = await openNode()
  await settled(main)
  expect(pageReads(), 'the read of this arrival').toBe(1)
  navigate('#/')
  await waitFor(() =>
    expect(
      within(screen.getByRole('main')).queryByRole('heading', {
        level: 2,
        name: en('node-engines'),
      }),
    ).toBeNull(),
  )
  navigate('#/node')
  await waitFor(() => expect(pageReads(), 'the page reads again').toBe(2))
  expect(bff.to('GET', '/api/node'), 'the node is read again too').toHaveLength(
    2,
  )
})

test('64 LO.1: Read again sends one GET /api/node and one GET /api/gateway/enabled', async () => {
  const { bff, main, pageReads } = await openNode()
  await settled(main)
  fireEvent.click(readAgain(main))
  await waitFor(() => expect(pageReads(), 'the reread').toBe(2))
  expect(bff.to('GET', '/api/node'), 'the node reread').toHaveLength(2)
})

test('64 LO.1: a second press of Read again while the read runs sends no second GET /api/gateway/enabled', async () => {
  const gate = deferred()
  let reads = 0
  const { main, pageReads } = await openNode({
    node: () => (++reads === 2 ? gate.promise : reply(200, NODE)),
  })
  await settled(main)
  fireEvent.click(readAgain(main))
  await waitFor(() => expect(pageReads()).toBe(2))
  fireEvent.click(readAgain(main))
  await act(async () => {})
  expect(pageReads(), 'no press while the read runs starts another').toBe(2)
  await act(async () => {
    gate.resolve(reply(200, NODE))
  })
})

test('64 LO.1 (MT.11): the tab return reads the metrics alone: no GET /api/node and no GET /api/gateway/enabled', async () => {
  const { bff, main, pageReads } = await openNode()
  await within(main).findByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  })
  const before = pageReads()
  const nodes = bff.to('GET', '/api/node').length
  const metrics = bff.to('GET', '/api/node/metrics').length
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => 'visible',
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/node/metrics'),
      'the tab-return read',
    ).toHaveLength(metrics + 1),
  )
  // The window closes when the app stops sending, not after one tick: a read
  // that lands a moment later under load is still inside it.
  await quiet(bff)
  expect(bff.to('GET', '/api/node'), 'no node read for the tab').toHaveLength(
    nodes,
  )
  expect(pageReads(), 'no gateway read for the tab').toBe(before)
})

// ── 64 LO.2: the row, installed ────────────────────────────────────────────

test.each([
  ['active', 'Running'],
  ['inactive', 'Stopped'],
  ['failed', 'Failed'],
  ['activating', 'Starting'],
  ['deactivating', 'Stopping'],
  ['reloading', en('instance-state-other', 'reloading')],
])(
  '64 LO.2: an installed gateway in state %s is the last host row, Gateway, its value the state shape then %s, with no link or button',
  async (state, word) => {
    const { main } = await openNode({ gatewayEnabled: () => installed(state) })
    await settled(main)
    const { term, dd } = gatewayRow(main)
    expect(term, 'the last row of the host list').toBe(en('node-gateway'))
    expect(
      dd?.firstElementChild?.getAttribute('aria-hidden'),
      'the state shape comes first, hidden from a reader',
    ).toBe('true')
    expect(dd?.textContent?.trim(), 'the state word').toBe(word)
    expect(
      dd?.querySelector('a, button, input, [role="button"]'),
      'a fact, not a control',
    ).toBeNull()
  },
)

// ── 64 LO.3: the row, not installed ────────────────────────────────────────

test('64 LO.3: a gateway that is not installed reads Not installed in a muted value and nothing else', async () => {
  const { main } = await openNode({
    gatewayEnabled: () =>
      reply(200, { installed: false, enabled: false, state: 'inactive' }),
  })
  await settled(main)
  const { term, dd } = gatewayRow(main)
  expect(term).toBe(en('node-gateway'))
  expect(dd?.classList.contains('muted'), 'a muted value').toBe(true)
  expect(dd?.textContent?.trim()).toBe(en('node-gateway-not-installed'))
  expect(dd?.children.length, 'no state shape and no link').toBe(0)
})

// ── 64 LO.4: the row, a failed read ───────────────────────────────────────

const GATEWAY_FAILURES: Array<[string, () => Response | Promise<Response>]> = [
  ['a status of 500', () => reply(500, 'a manager detail')],
  [
    'a 503 client-unavailable',
    () => reply(503, { key: 'client-unavailable', args: [] }),
  ],
  ['a network failure', () => Promise.reject(new TypeError('failed to fetch'))],
  [
    'the time limit',
    () => Promise.reject(new DOMException('timed out', 'TimeoutError')),
  ],
  ['a body that is not json', () => reply(200, 'not json')],
  ['a body that is not an object', () => reply(200, [])],
  [
    'no boolean installed',
    () => reply(200, { enabled: false, state: 'inactive' }),
  ],
  [
    'installed that is not a boolean',
    () => reply(200, { installed: 'yes', enabled: false, state: 'inactive' }),
  ],
  [
    'installed with no string state',
    () => reply(200, { installed: true, enabled: false }),
  ],
]

test.each(GATEWAY_FAILURES)(
  '64 LO.4: a gateway read answering %s is a muted Could not be read row, and the rest of the page stays',
  async (_what, gatewayEnabled) => {
    const { main } = await openNode({ gatewayEnabled })
    await settled(main)
    const { term, dd } = gatewayRow(main)
    expect(term).toBe(en('node-gateway'))
    expect(dd?.classList.contains('muted'), 'a muted value').toBe(true)
    expect(dd?.textContent?.trim()).toBe(en('node-gateway-failed'))
    expect(
      within(main).queryByRole('heading', {
        level: 1,
        name: en('signin-title'),
      }),
      'no sign-in page',
    ).toBeNull()
    expect(
      main.querySelector('dl.assets')?.querySelectorAll(':scope > dt').length,
      'the four host rows and the Gateway row',
    ).toBe(5)
  },
)

test.each([
  [401, 'session-required'],
  [403, 'session-not-administrator'],
])(
  '64 LO.4: a gateway read answering %i %s signs nobody out and moves no focus: the page stays and its row reads Could not be read',
  async (status, key) => {
    const { main } = await openNode({
      gatewayEnabled: () => reply(status, { key, args: [] }),
    })
    await settled(main)
    const h1 = within(main).getByRole('heading', {
      level: 1,
      name: en('nav-this-node'),
    })
    await waitFor(() => expect(document.activeElement).toBe(h1))
    expect(gatewayRow(main).dd?.textContent?.trim()).toBe(
      en('node-gateway-failed'),
    )
    expect(
      screen.queryByRole('heading', { level: 1, name: en('signin-title') }),
      'the sign-in page does not show',
    ).toBeNull()
    expect(document.activeElement, 'the focus did not move').toBe(h1)
  },
)

test('64 LO.4: a Read again whose gateway read fails keeps the row the page last showed, and the status line still says the node was read', async () => {
  let reads = 0
  const { bff, main, pageReads } = await openNode({
    gatewayEnabled: () =>
      ++reads === 1
        ? installed('active')
        : reply(503, { key: 'client-unavailable', args: [] }),
  })
  await settled(main)
  expect(gatewayRow(main).dd?.textContent?.trim()).toBe(
    en('instance-state-active'),
  )
  fireEvent.click(readAgain(main))
  await waitFor(() => expect(pageReads(), 'the reread').toBe(2))
  await waitFor(() =>
    expect(
      within(main)
        .getAllByRole('status')
        .some((s) => /^Read again at .+\.$/.test(s.textContent ?? '')),
      'the node read says it is done',
    ).toBe(true),
  )
  expect(gatewayRow(main).term).toBe(en('node-gateway'))
  expect(
    gatewayRow(main).dd?.textContent?.trim(),
    'the row the page last showed',
  ).toBe(en('instance-state-active'))
  expect(bff.to('GET', '/api/node')).toHaveLength(2)
})

// ── 64 LO.5: one render ───────────────────────────────────────────────────

test('64 LO.5: while the gateway read is open the skeleton shows, though the node has answered; the page renders whole when the gateway answers', async () => {
  const gate = deferred()
  const { bff, main } = await openNode({
    gatewayEnabled: () => gate.promise,
  })
  await waitFor(() => expect(bff.to('GET', '/api/node')).toHaveLength(1))
  await within(main).findByText(en('node-loading'))
  expect(
    main.querySelectorAll('dl').length,
    'no list while the gateway read is open',
  ).toBe(0)
  await act(async () => {
    gate.resolve(installed('active'))
  })
  await settled(main)
  expect(gatewayRow(main).term).toBe(en('node-gateway'))
})

test('64 LO.5: when GET /api/node fails the page shows its failure and no Gateway row, whatever the gateway answers', async () => {
  const { main } = await openNode({
    node: () => reply(500, 'a manager detail'),
    gatewayEnabled: () => installed('active'),
  })
  await within(main).findByText(en('node-failed'))
  const terms = Array.from(main.querySelectorAll('dt')).map((dt) =>
    dt.textContent?.trim(),
  )
  expect(terms, 'no Gateway term without the host list').not.toContain(
    en('node-gateway'),
  )
})

test('64 LO.5 (amended by 70 MT.2): with the node answered and the probe still open, the page renders at once: the probe, read only when no card has a reading, does not hold the skeleton', async () => {
  const probe = deferred()
  const { bff, main } = await openNode({
    // 70 MT.2: no card reading puts the GPU part in probe mode, so the probe is read.
    metrics: {
      ...METRICS,
      gpus: [{ pci: '0000:03:00.0', reason: 'memory-no-source' }],
    },
    devices: () => probe.promise,
    gatewayEnabled: () => installed('active'),
  })
  await waitFor(() =>
    expect(bff.to('GET', '/api/node/devices')).toHaveLength(1),
  )
  await settled(main)
  expect(gatewayRow(main).term).toBe(en('node-gateway'))
  await act(async () => {
    probe.resolve(reply(200, { probedAt: null, devices: [] }))
  })
})
