// Brief 30 (fe/briefs/30-not-converged.md), slice N1: an instance whose latest
// settings did not apply shows a notice on its Overview tile and on its page.
// "30 N1.n" is the brief's criterion n. The whole app renders against a fake
// bff (mocked fetch). The notice is `p.notice` with the triangle-alert icon;
// the reason's words are the `api-<key>` text with the instance's name for the
// instance id (N1.4). The address form's dirty state is in
// InstanceAddressDirty30.test.tsx.
import { act, cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { Icon } from './Icon.tsx'
import { instanceProfileHref } from './route.ts'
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

const ITEM: Instance = {
  id: ID,
  engine: 'llama.cpp',
  state: 'active',
  port: 8580,
  label: NAME,
  hostname: '10.0.0.9',
  // A converted record (66c BI.10): a row with no bind carries the legacy Notice.
  bind: 'all',
  dynamicPort: false,
  urls: [],
  tags: [],
  instanceTags: [],
  boot: null,
  serverProfile: null,
  instanceProfile: null,
  removable: false,
}

/** The reason of the memory refusal, as the list's row carries it (N1.4). */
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
  await within(main).findByRole('button', { name: en('run-stop') })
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

const UNFIT_TEXT =
  'The latest settings of this instance are not applied. ' +
  MODEL +
  ' does not fit the GPU memory of instance Edge: it needs 2048 MiB, the GPUs of its server profile have 1024 MiB. Lower its Context size or pick a smaller K-cache type or V-cache type (on its page in the instance profile), or let the server profile use more GPUs.'

// ── 30 N1.2: which items are unfit ──────────────────────────────────────────

// An item with no usable reason: the text of the notice is the bare sentence.
const NO_REASON: [string, Partial<Instance>][] = [
  ['a reason of null', { reason: null }],
  ['no reason at all', {}],
  ['a reason that is a string', { reason: MODEL }],
  ['a reason with no key', { reason: { args: [MODEL] } }],
  ['a reason whose key is a number', { reason: { key: 7, args: [] } }],
  [
    'a reason whose args are not an array',
    { reason: { key: 'model-profile-over-memory', args: 'x' } },
  ],
  [
    'a reason whose args are not strings',
    { reason: { key: 'model-profile-over-memory', args: [1, 2] } },
  ],
  ['a reason with no args', { reason: { key: 'model-profile-over-memory' } }],
]

for (const [what, extra] of NO_REASON) {
  test(`30 N1.2: an unfit item with ${what} shows the notice with no reason text, trimmed`, async () => {
    const { main } = await instancePage({ ...ITEM, converged: false, ...extra })
    const notice = main.querySelector('p.notice')
    expect(notice, 'the notice').not.toBeNull()
    expect(notice!.textContent, 'its words').toBe(
      'The latest settings of this instance are not applied.',
    )
  })
}

const FIT: [string, Partial<Instance>][] = [
  ['converged true', { converged: true, reason: MEMORY }],
  ['converged missing', { reason: MEMORY }],
  ['converged the string false', { converged: 'false', reason: MEMORY }],
  ['converged 0', { converged: 0, reason: MEMORY }],
  ['converged null', { converged: null, reason: MEMORY }],
]

for (const [what, extra] of FIT) {
  test(`30 N1.2: an item with ${what} is not unfit: no notice on its tile or page`, async () => {
    const other = { ...ITEM, id: 'a1b2c3d4', label: 'Other' }
    const { main } = await overview([{ ...ITEM, ...extra }, other])
    expect(main.querySelector('.tile p.notice'), 'the Overview').toBeNull()
    cleanup()
    const page = await instancePage({ ...ITEM, ...extra })
    expect(page.main.querySelector('p.notice'), 'the page').toBeNull()
  })
}

// ── 30 N1.3: the Overview tile ──────────────────────────────────────────────

test('30 N1.3: an unfit tile has a notice of the icon and the words after its head and before its facts, with no link and no live region', async () => {
  const { main } = await overview([
    { ...ITEM, converged: false, reason: MEMORY },
  ])
  const tile = tileOf(main, NAME)
  const notice = tile.querySelector<HTMLElement>('p.notice')
  expect(notice, 'the notice').not.toBeNull()
  expect(notice!.textContent, 'its words').toBe('Latest settings not applied')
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

test('30 N1.3: with the engine line showing, the notice follows the engine line and precedes the facts', async () => {
  const other = { ...ITEM, id: 'a1b2c3d4', label: 'Other', engine: 'other' }
  const { main } = await overview([
    { ...ITEM, converged: false, reason: MEMORY },
    other,
  ])
  const tile = tileOf(main, NAME)
  const line = tile.querySelector('.tile-engine')
  expect(line, 'the engine line shows: two engines').not.toBeNull()
  const notice = tile.querySelector('p.notice')!
  expect(before(line!, notice), 'after the engine line').toBe(true)
  expect(before(notice, tile.querySelector('dl.tile-facts')!)).toBe(true)
})

test('30 N1.3: a fit tile has no notice, and an unfit tile beside it has its own only', async () => {
  const other = { ...ITEM, id: 'a1b2c3d4', label: 'Other' }
  const { main } = await overview([
    { ...ITEM, converged: false, reason: MEMORY },
    other,
  ])
  expect(tileOf(main, NAME).querySelectorAll('p.notice'), 'unfit').toHaveLength(
    1,
  )
  expect(
    tileOf(main, 'Other').querySelectorAll('p.notice'),
    'fit',
  ).toHaveLength(0)
})

// ── 30 N1.4: the instance page ──────────────────────────────────────────────

test('30 N1.4: an unfit instance page has the notice after its state line and before the run buttons, with the icon and the words of the memory reason', async () => {
  const { main } = await instancePage({
    ...ITEM,
    converged: false,
    reason: MEMORY,
  })
  const header = main.querySelector('.instance-header') as HTMLElement
  const notice = header.querySelector<HTMLElement>('p.notice')
  expect(notice, 'the notice').not.toBeNull()
  expect(notice!.textContent, 'its words').toBe(UNFIT_TEXT)
  expect(
    notice!.querySelector('span')?.textContent,
    'the words are the span text (30 N3.6)',
  ).toBe(UNFIT_TEXT)
  expect(notice!.innerHTML, 'the triangle-alert icon').toContain(
    triangleMarkup(),
  )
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

const REASONS: [string, { key: string; args: string[] }, string][] = [
  [
    'a device outside the server profile',
    {
      key: 'model-profile-device-outside',
      args: [MODEL, ID, 'main-gpu', 'GPU3'],
    },
    en(
      'unfit-instance',
      en('api-model-profile-device-outside', MODEL, NAME, 'main-gpu', 'GPU3'),
    ),
  ],
  [
    'load-on-startup over the maximum',
    { key: 'load-on-startup-over-max', args: ['3', '2', ID] },
    en('unfit-instance', en('api-load-on-startup-over-max', '3', '2', NAME)),
  ],
  [
    'load-on-startup with no maximum',
    { key: 'load-on-startup-unlimited', args: ['3', ID] },
    en('unfit-instance', en('api-load-on-startup-unlimited', '3', NAME)),
  ],
  [
    'a key the page does not know',
    { key: 'future-reason', args: ['x'] },
    'The latest settings of this instance are not applied. The reason is future-reason.',
  ],
]

for (const [what, reason, text] of REASONS) {
  test(`30 N1.4: a reason of ${what} shows its words, the instance named by its name, and no id`, async () => {
    const { main } = await instancePage({
      ...ITEM,
      converged: false,
      reason,
    })
    expect(main.querySelector('p.notice')!.textContent).toBe(text)
    expect(main.textContent).not.toContain(ID)
  })
}

// ── 30 N1.4: whose name the words carry ─────────────────────────────────────

test('30 N1.4: a reason that names another instance of the list shows that instance by its name, and no id', async () => {
  const other = { ...ITEM, id: 'a1b2c3d4', label: 'Other' }
  startAt(`#/instances/${ID}`)
  fakeBff({
    instances: [
      {
        ...ITEM,
        converged: false,
        reason: {
          key: 'model-profile-over-memory',
          args: [MODEL, other.id, '2048', '1024'],
        },
      },
      other,
    ],
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: en('run-stop') })
  expect(main.querySelector('p.notice')!.textContent).toBe(
    `The latest settings of this instance are not applied. ${en('api-model-profile-over-memory', MODEL, 'Other', '2048', '1024')}`,
  )
  expect(main.textContent, 'no id in the text').not.toContain(other.id)
})

test('30 N1.4: a reason that names an id the list does not hold shows the name-unread text, and no id', async () => {
  const { main } = await instancePage({
    ...ITEM,
    converged: false,
    reason: {
      key: 'model-profile-over-memory',
      args: [MODEL, 'deadbeef', '2048', '1024'],
    },
  })
  expect(main.querySelector('p.notice')!.textContent).toBe(
    `The latest settings of this instance are not applied. ${en('api-model-profile-over-memory', MODEL, en('name-unread'), '2048', '1024')}`,
  )
  expect(main.textContent, 'no id in the text').not.toContain('deadbeef')
})

test('30 N1.4: a reason with fewer args than its key takes shows the unknown-key text with the key', async () => {
  const { main } = await instancePage({
    ...ITEM,
    converged: false,
    reason: { key: 'model-profile-over-memory', args: [MODEL, ID, '2048'] },
  })
  expect(main.querySelector('p.notice')!.textContent).toBe(
    'The latest settings of this instance are not applied. The reason is model-profile-over-memory.',
  )
})

// ── 30 N1.5: the notice follows the poll ────────────────────────────────────

test('30 N1.5: the notice appears and goes with the polled read, with no live region and no focus move', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await instancePage(ITEM)
  expect(main.querySelector('p.notice'), 'fit at first').toBeNull()
  const focused = document.activeElement
  bff.setInstances([{ ...ITEM, converged: false, reason: MEMORY }])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6_000)
  })
  const notice = main.querySelector<HTMLElement>('p.notice')
  expect(notice, 'the poll brought the notice').not.toBeNull()
  expect(notice!.textContent).toBe(UNFIT_TEXT)
  expect(notice!.getAttribute('role'), 'no role').toBeNull()
  expect(
    notice!.closest('[aria-live], [role="status"], [role="alert"]'),
    'no live region',
  ).toBeNull()
  expect(document.activeElement, 'the focus did not move').toBe(focused)
  bff.setInstances([{ ...ITEM, converged: true, reason: null }])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6_000)
  })
  expect(
    main.querySelector('p.notice'),
    'the next poll takes it away',
  ).toBeNull()
})

// ── 30 N3.6: the notice ends with a link to the instance profile ────────────

test('30 N3.6: an unfit instance with an instance profile ends its notice with a link to that profile, after the words', async () => {
  const { main } = await instancePage({
    ...ITEM,
    instanceProfile: 'office',
    converged: false,
    reason: MEMORY,
  })
  const notice = main.querySelector<HTMLElement>('p.notice')
  expect(notice, 'the notice').not.toBeNull()
  const words = notice!.querySelector('span')!
  const link = within(words).getByRole('link', {
    name: en('unfit-profile-link'),
  })
  expect(words.lastElementChild, 'the link is the span last child').toBe(link)
  expect(
    words.textContent?.startsWith(UNFIT_TEXT),
    'the words come first',
  ).toBe(true)
  expect(link.getAttribute('href')).toBe(instanceProfileHref('office'))
})

for (const [what, profile] of [
  ['no instance profile', null],
  ['an empty instance profile', ''],
] as const) {
  test(`30 N3.6: an unfit instance with ${what} has its notice with no link`, async () => {
    const { main } = await instancePage({
      ...ITEM,
      instanceProfile: profile,
      converged: false,
      reason: MEMORY,
    })
    const notice = main.querySelector<HTMLElement>('p.notice')
    expect(notice, 'the notice').not.toBeNull()
    expect(notice!.querySelector('a'), 'no link').toBeNull()
  })
}
