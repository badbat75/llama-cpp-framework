// Brief 44 (fe/briefs/44-download-warning.md), slice DW6: an instance whose
// model download will fail shows a warning on its Overview tile and on its
// page. "44.n" is the brief's criterion n. The whole app renders against a fake
// bff (mocked fetch). The warning is `p.notice.download-warning` with the
// triangle-alert icon; the reason's words are the `api-models-dir-not-writable`
// text with the instance's name for the instance id. The reason notice of brief
// 30 is the other notice of the same look (InstanceUnfit30.test.tsx).
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { Icon } from './Icon.tsx'
import { instanceProfileHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  before,
  en,
  fakeBff,
  startAt,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

/** An instance id of 8 hex digits, distinct from every name, so a page that
 * shows the id anywhere is caught. */
const ID = 'c0ffee12'
const NAME = 'Edge'
/** A model profile name of 64 characters. */
const MODEL = `model-${'a'.repeat(58)}`
const FOLDER = '/var/lib/private-ai/models'
const ACCOUNT = 'private-ai'

const ITEM: Instance = {
  id: ID,
  engine: 'llama.cpp',
  state: 'active',
  port: 8580,
  label: NAME,
  hostname: '10.0.0.9',
  tags: [],
  instanceTags: [],
  boot: null,
  serverProfile: null,
  instanceProfile: null,
  removable: false,
}

/** The warning of the manager's models-folder probe (DW5): the model profile,
 * the instance by its id, the folder and the account. */
const WARNING = {
  key: 'models-dir-not-writable',
  args: [MODEL, ID, FOLDER, ACCOUNT],
}

/** The page's sentence (44.4 as brief 45.2 amends it), written out: the folder
 * once, the instance not named. */
const PAGE_TEXT =
  `A model download will fail: model profile ${MODEL} cannot save its model file in ${FOLDER}, ` +
  `because the account ${ACCOUNT} has no write access to it. Give ${ACCOUNT} write access to that ` +
  'folder on the server machine. It is checked again at the next Start or Restart.'

/** The tile's one line (44.3), written out. */
const TILE_TEXT = 'A model download will fail'

/** The reason of brief 30's memory refusal, for a tile or page that is unfit too. */
const MEMORY = {
  key: 'model-profile-over-memory',
  args: [MODEL, ID, '2048', '1024'],
}

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  startAt('')
})

/** The Overview, once its tiles are read. */
async function overview(items: Instance[], options: BffOptions = {}) {
  startAt('#/')
  const bff = fakeBff({ instances: items, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('link', { name: NAME })
  return { bff, main }
}

/** The instance page, once its Stop or Start verb is read. */
async function instancePage(item: Instance, options: BffOptions = {}) {
  startAt(`#/instances/${ID}`)
  const bff = fakeBff({ instances: [item], ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', {
    name: en(item.state === 'active' ? 'run-stop' : 'run-start'),
  })
  return { bff, main }
}

/** The tile of the instance `name` (its name is the tile's link). */
function tileOf(main: HTMLElement, name: string): HTMLElement {
  const tile = within(main).getByRole('link', { name }).closest('.tile')
  expect(tile, `the tile of ${name}`).not.toBeNull()
  return tile as HTMLElement
}

/** The markup of the triangle-alert icon, as `Icon` draws it. */
function triangleMarkup(): string {
  const probe = render(<Icon name="triangle-alert" />)
  const markup = probe.container.innerHTML
  probe.unmount()
  return markup
}

// ── 44.1: the three texts ───────────────────────────────────────────────────

test('44.1: en_US.json holds the three download-warning texts, exactly', () => {
  const table: Record<string, string> = strings
  expect(table['api-models-dir-not-writable'], 'the reason words').toBe(
    'Instance {1} cannot download model profile {0}: its account {3} cannot write to the folder {2}. Give {3} write access to {2} on the server machine.',
  )
  expect(table['download-warning-tile'], 'the tile line').toBe(
    'A model download will fail',
  )
  expect(table['download-warning-instance'], 'the page sentence').toBe(
    'A model download of this instance will fail. {0} It is checked again at the next Start or Restart.',
  )
})

// ── 44.2: which items carry a warning ───────────────────────────────────────

// A warning of any other shape is no warning: no notice on the page.
const NO_WARNING: [string, Partial<Instance>][] = [
  ['a warning of null', { warning: null }],
  ['no warning at all', {}],
  ['a warning that is a string', { warning: MODEL }],
  ['a warning with no key', { warning: { args: WARNING.args } }],
  ['a warning whose key is a number', { warning: { key: 7, args: [] } }],
  ['a warning with no args', { warning: { key: WARNING.key } }],
  [
    'a warning whose args are not an array',
    { warning: { key: WARNING.key, args: 'x' } },
  ],
  [
    'a warning whose args are not strings',
    { warning: { key: WARNING.key, args: [1, 2, 3, 4] } },
  ],
]

for (const [what, extra] of NO_WARNING) {
  test(`44.2: an item with ${what} shows no download warning on its page`, async () => {
    const { main } = await instancePage({ ...ITEM, ...extra })
    expect(main.querySelector('.download-warning'), 'the page').toBeNull()
  })
}

test('44.2: an item whose warning is an object with a key and string args is a warning', async () => {
  const { main } = await instancePage({ ...ITEM, warning: WARNING })
  expect(
    main.querySelector('p.notice.download-warning'),
    'the page',
  ).not.toBeNull()
})

// ── 44.3: the Overview tile ─────────────────────────────────────────────────

test('44.3: a tile with a warning has a download-warning notice of the icon and the tile line, after the head and before the facts, with no link and no live region', async () => {
  const { main } = await overview([{ ...ITEM, warning: WARNING }])
  const tile = tileOf(main, NAME)
  const notice = tile.querySelector<HTMLElement>('p.notice.download-warning')
  expect(notice, 'the notice').not.toBeNull()
  expect(notice!.textContent, 'its words').toBe(TILE_TEXT)
  expect(notice!.innerHTML, 'the triangle-alert icon').toContain(
    triangleMarkup(),
  )
  expect(notice!.querySelector('a, button'), 'no link in it').toBeNull()
  expect(notice!.getAttribute('role'), 'no role').toBeNull()
  expect(
    notice!.closest('[aria-live], [role="status"], [role="alert"]'),
    'no live region around it',
  ).toBeNull()
  const head = tile.querySelector('.tile-head')!
  const facts = tile.querySelector('dl.tile-facts')!
  expect(before(head, notice!), 'after the head').toBe(true)
  expect(before(notice!, facts), 'before the facts').toBe(true)
  // The tile's name still links to the page that says why.
  expect(
    within(tile).getByRole('link', { name: NAME }).getAttribute('href'),
    'the name links to the page',
  ).toBe(`#/instances/${ID}`)
})

test('44.3: with the engine line showing, the warning follows the engine line and precedes the facts', async () => {
  const other = { ...ITEM, id: 'a1b2c3d4', label: 'Other', engine: 'other' }
  const { main } = await overview([{ ...ITEM, warning: WARNING }, other])
  const tile = tileOf(main, NAME)
  const line = tile.querySelector('.tile-engine')
  expect(line, 'the engine line shows: two engines').not.toBeNull()
  const notice = tile.querySelector('p.notice.download-warning')
  expect(notice, 'the notice').not.toBeNull()
  expect(before(line!, notice!), 'after the engine line').toBe(true)
  expect(before(notice!, tile.querySelector('dl.tile-facts')!)).toBe(true)
})

test('44.3: a tile without a warning has no download-warning notice, and a tile with one has its own only', async () => {
  const other = { ...ITEM, id: 'a1b2c3d4', label: 'Other' }
  const { main } = await overview([{ ...ITEM, warning: WARNING }, other])
  expect(
    tileOf(main, NAME).querySelectorAll('p.notice.download-warning'),
    'warned',
  ).toHaveLength(1)
  expect(
    tileOf(main, 'Other').querySelectorAll('.download-warning'),
    'not warned',
  ).toHaveLength(0)
})

// ── 44.4: the instance page ─────────────────────────────────────────────────

test('44.4: the page has the download-warning notice after its state line and before the run buttons, with the icon and the whole sentence', async () => {
  const { main } = await instancePage({ ...ITEM, warning: WARNING })
  const header = main.querySelector('.instance-header') as HTMLElement
  const notice = header.querySelector<HTMLElement>('p.notice.download-warning')
  expect(notice, 'the notice').not.toBeNull()
  expect(notice!.textContent, 'its words').toBe(PAGE_TEXT)
  expect(
    notice!.querySelectorAll(':scope > span'),
    'one direct span holds the words',
  ).toHaveLength(1)
  expect(notice!.querySelector('span')!.textContent).toBe(PAGE_TEXT)
  expect(notice!.innerHTML, 'the triangle-alert icon').toContain(
    triangleMarkup(),
  )
  expect(notice!.querySelector('a, button'), 'no link inside it').toBeNull()
  const state = Array.from(header.querySelectorAll('p')).find((p) =>
    p.textContent.startsWith('State:'),
  )
  expect(state, 'the state line').toBeDefined()
  const run = within(main).getByRole('button', { name: en('run-stop') })
  expect(before(state!, notice!), 'after the state line').toBe(true)
  expect(before(notice!, run), 'before the run buttons').toBe(true)
  // The id is the route, never the text of the page (brief 16, the names).
  expect(main.textContent, 'no id in the text').not.toContain(ID)
})

// ── 44.5: a key or a count the page does not know ───────────────────────────

const UNKNOWN: [string, { key: string; args: string[] }][] = [
  ['a key the page does not know', { key: 'future-warning', args: ['x'] }],
  [
    'a known key with fewer args than it takes',
    { key: WARNING.key, args: [MODEL, ID, FOLDER] },
  ],
]

for (const [what, warning] of UNKNOWN) {
  test(`44.5: a warning of ${what} says the reason is its key, and the tile line is the same`, async () => {
    const { main } = await instancePage({ ...ITEM, warning })
    expect(
      main.querySelector('p.notice.download-warning'),
      'the notice',
    ).not.toBeNull()
    expect(main.querySelector('p.notice.download-warning')!.textContent).toBe(
      `A model download of this instance will fail. The reason is ${warning.key}. It is checked again at the next Start or Restart.`,
    )
    cleanup()
    const tiles = await overview([{ ...ITEM, warning }])
    const tileNotice = tileOf(tiles.main, NAME).querySelector(
      'p.notice.download-warning',
    )
    expect(tileNotice, 'the tile notice').not.toBeNull()
    expect(tileNotice!.textContent).toBe(TILE_TEXT)
  })
}

// ── 44.6: the reason and the warning together ───────────────────────────────

test('44.6: an instance with a reason and a warning shows the reason notice first, each with its own words, on the page', async () => {
  const { main } = await instancePage({
    ...ITEM,
    instanceProfile: 'office',
    converged: false,
    reason: MEMORY,
    warning: WARNING,
  })
  const notices = Array.from(main.querySelectorAll<HTMLElement>('p.notice'))
  expect(notices, 'two notices').toHaveLength(2)
  const [reason, warning] = notices as [HTMLElement, HTMLElement]
  expect(
    reason.classList.contains('download-warning'),
    'the first is the reason',
  ).toBe(false)
  expect(
    reason.textContent!.startsWith(
      'The latest settings of this instance are not applied.',
    ),
    'its words',
  ).toBe(true)
  expect(
    within(reason)
      .getByRole('link', { name: en('unfit-profile-link') })
      .getAttribute('href'),
    'the reason keeps its link to the instance profile',
  ).toBe(instanceProfileHref('office'))
  expect(
    warning.classList.contains('download-warning'),
    'the second is the warning',
  ).toBe(true)
  expect(warning.textContent).toBe(PAGE_TEXT)
  expect(before(reason, warning), 'the reason before the warning').toBe(true)
  const run = within(main).getByRole('button', { name: en('run-stop') })
  expect(before(warning, run), 'both before the run buttons').toBe(true)
})

test('44.6: a tile with a reason and a warning shows the reason notice first, then the warning', async () => {
  const { main } = await overview([
    { ...ITEM, converged: false, reason: MEMORY, warning: WARNING },
  ])
  const tile = tileOf(main, NAME)
  const notices = tile.querySelectorAll<HTMLElement>('p.notice')
  expect(notices, 'two notices').toHaveLength(2)
  expect(notices[0]!.textContent, 'the reason first').toBe(en('unfit-tile'))
  expect(
    notices[1]!.classList.contains('download-warning'),
    'the warning second',
  ).toBe(true)
  expect(notices[1]!.textContent).toBe(TILE_TEXT)
  expect(before(notices[0]!, notices[1]!), 'in that order').toBe(true)
})

// ── 44.7: the warning follows the poll, quietly ─────────────────────────────

test('44.7: the warning appears and goes with the polled read of the page, with no live region and no focus move', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await instancePage(ITEM)
  expect(main.querySelector('.download-warning'), 'fit at first').toBeNull()
  const focused = document.activeElement
  bff.setInstances([{ ...ITEM, warning: WARNING }])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6_000)
  })
  const notice = main.querySelector<HTMLElement>('p.notice.download-warning')
  expect(notice, 'the poll brought the warning').not.toBeNull()
  expect(notice!.textContent).toBe(PAGE_TEXT)
  expect(notice!.getAttribute('role'), 'no role').toBeNull()
  expect(
    notice!.closest('[aria-live], [role="status"], [role="alert"]'),
    'no live region',
  ).toBeNull()
  expect(document.activeElement, 'the focus did not move').toBe(focused)
  bff.setInstances([{ ...ITEM, warning: null }])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6_000)
  })
  expect(
    main.querySelector('.download-warning'),
    'the next poll takes it away',
  ).toBeNull()
})

test('44.7: the warning on a tile shows when the Overview opens with a warned instance, and when it is opened again after the warning appears, with no live region and no focus move', async () => {
  // The Overview reads once on opening and is not polled (1c.41), so the
  // warning comes with the read of an opening, never with a clock tick.
  const { bff, main } = await overview([ITEM])
  expect(main.querySelector('.download-warning'), 'fit at first').toBeNull()
  cleanup()
  bff.setInstances([{ ...ITEM, warning: WARNING }])
  const focused = document.activeElement
  startAt('#/')
  render(<App />)
  const reopened = screen.getByRole('main')
  await within(reopened).findByRole('link', { name: NAME })
  const notice = tileOf(reopened, NAME).querySelector<HTMLElement>(
    'p.notice.download-warning',
  )
  expect(notice, 'the opening read brought the warning').not.toBeNull()
  expect(notice!.textContent).toBe(TILE_TEXT)
  expect(
    notice!.closest('[aria-live], [role="status"], [role="alert"]'),
    'no live region',
  ).toBeNull()
  expect(document.activeElement, 'the focus did not move').toBe(focused)
  // The icon is decorative (its svg is hidden from the reader); the words carry
  // the meaning, so the notice's text is the sentence alone.
  expect(
    notice!.querySelector('svg')?.getAttribute('aria-hidden'),
    'the icon is decorative',
  ).toBe('true')
})

// ── 44.8: no control changes ────────────────────────────────────────────────

test('44.8: a stopped instance with a warning keeps Start enabled on its tile, and Start sends the request it sends without one', async () => {
  const stopped = { ...ITEM, state: 'inactive' }
  const { bff, main } = await overview([{ ...stopped, warning: WARNING }])
  const start = within(tileOf(main, NAME)).getByRole('button', {
    name: `${en('run-start')} ${NAME}`,
  })
  expect(start.getAttribute('aria-disabled'), 'enabled').not.toBe('true')
  fireEvent.click(start)
  await vi.waitFor(() =>
    expect(bff.to('POST', `/api/instances/${ID}/start`)).toHaveLength(1),
  )
})

test('44.8: on the page, Start is enabled and sends the same call with the warning as without it', async () => {
  const stopped = { ...ITEM, state: 'inactive' }
  const withWarning = await instancePage({ ...stopped, warning: WARNING })
  const startA = within(withWarning.main).getByRole('button', {
    name: en('run-start'),
  })
  expect(
    startA.getAttribute('aria-disabled'),
    'enabled with the warning',
  ).not.toBe('true')
  fireEvent.click(startA)
  await vi.waitFor(() =>
    expect(
      withWarning.bff.to('POST', `/api/instances/${ID}/start`),
    ).toHaveLength(1),
  )
  const sentWith = withWarning.bff.calls.filter((c) => c.method === 'POST')
  cleanup()
  const without = await instancePage(stopped)
  fireEvent.click(
    within(without.main).getByRole('button', { name: en('run-start') }),
  )
  await vi.waitFor(() =>
    expect(without.bff.to('POST', `/api/instances/${ID}/start`)).toHaveLength(
      1,
    ),
  )
  const sentWithout = without.bff.calls.filter((c) => c.method === 'POST')
  expect(sentWith, 'the same request').toEqual(sentWithout)
})

test('44.8: the notice holds no focusable element, so the Tab order has no new stop', async () => {
  const { main } = await instancePage({ ...ITEM, warning: WARNING })
  const notice = main.querySelector<HTMLElement>('p.notice.download-warning')
  expect(notice, 'the notice').not.toBeNull()
  expect(
    notice!.querySelectorAll('a, button, input, select, textarea, [tabindex]'),
    'nothing to focus in it',
  ).toHaveLength(0)
})

// ── 44.6 (DW6): the tile's two notices are spaced by the tile's gap alone ──

// jsdom applies no sheet and draws no boxes, so the margin is read from the
// stylesheet as text, the way Reflow.test.ts reads it. The global `p` rule
// (margin-bottom --space-3) has a lower specificity than a `.tile > .notice`
// rule, so the rule that targets a notice that is a direct child of `.tile`
// wins the margin of its notices.
test('44.6 DW6: the rule of a notice that is a direct child of .tile sets margin 0, so the tile gap alone spaces two notices', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  const targets = rules.filter((m) =>
    m[1]
      .split(',')
      .some((s) =>
        ['.tile>.notice', '.tile>p.notice'].includes(s.replace(/\s+/g, '')),
      ),
  )
  expect(
    targets,
    'the rule of a notice that is a direct child of .tile',
  ).toHaveLength(1)
  expect(
    /(?:^|;)\s*margin\s*:\s*0\s*(?:;|$)/.test(targets[0]![2]!.trim()),
    'it sets margin: 0',
  ).toBe(true)
})
