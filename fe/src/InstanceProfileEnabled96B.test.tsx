// Brief 96, sub-slice B (fe/briefs/96-configuration-enabled.md, criteria 96.14
// to 96.21): the Switch on the entry page (the field after Name clients select),
// its write and status (the same as the table's), the form that stays editable,
// the Used by table's "(disabled)" tag and muted row, Delete still blocked, and
// the reads that treat a missing or odd flag as on. The UX check's states
// (96.22, 96.23) are in InstanceProfileEnabled96BUx.test.ts. One behaviour per
// test; the name cites the criterion.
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
import { fieldId } from './ModelProfileCards.tsx'
import { instanceProfileModelHref } from './route.ts'
import {
  DEVICES,
  INSTANCES,
  deferred,
  before,
  en,
  fakeBff,
  held,
  instanceProfileModelEntryDoc,
  MODEL_PROFILE_ID,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture: `coder` holds Qwen3-27B_cp01, a configuration of SOURCE ──

const PROFILE = 'coder'
const SHADOW = '9c0d1e2f'
const NAME = 'Qwen3-27B_cp01'
const SOURCE = '1ffa699d'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${SHADOW}`
const ENTRY_SWITCH = `${ENTRY}/enabled`

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]
const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE], usedBy: [] },
]
const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Coder' },
  model: { [SOURCE]: 'Qwen3-27B' },
}
const MODEL_POOL: ModelProfile[] = [
  {
    id: SOURCE,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]

/** The entry's read: the configuration NAME, at `revision`, with `extra` keys
 *  (`enabled` when the test gives it; absent otherwise, which reads as on). */
function entryBody(
  revision: string,
  extra: Record<string, unknown> = {},
  values: Record<string, string | null> = {},
) {
  return instanceProfileModelEntryDoc(values, {
    profile: PROFILE,
    server: 'default',
    model: SHADOW,
    name: NAME,
    shadowOf: { id: SOURCE, name: 'Qwen3-27B' },
    revision,
    ...extra,
  })
}

beforeEach(() => startAt(instanceProfileModelHref(PROFILE, SHADOW)))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers: the entry page ─────────────────────────────────────────────

/** The entry page of SHADOW, quiet, with the read and the answers the test gives. */
async function openEntry(options: BffOptions = {}) {
  startAt(instanceProfileModelHref(PROFILE, SHADOW))
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'default',
        models: [{ id: SHADOW, keys: 10 }],
        usedBy: [],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () => reply(200, entryBody('r1')),
    serverProfiles: SERVERS,
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'CUDA1'] })),
    profileNames: NAMES,
    modelProfiles: MODEL_POOL,
    devices: DEVICES,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  await quiet(bff)
  return { bff, main }
}

/** The Name clients select field. */
function nameField(main: HTMLElement): HTMLInputElement {
  return within(main).getByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  }) as HTMLInputElement
}

/** The entry's Switch, named Serve {name} (96.14: the same name as the row). */
function entrySwitch(main: HTMLElement): HTMLInputElement {
  return within(main).getByRole('switch', {
    name: en('instance-profile-model-enabled-switch', NAME),
  }) as HTMLInputElement
}

/** The sticky Save bar of the page. */
function barOf(main: HTMLElement): HTMLElement {
  const el = main.querySelector('.save-bar')
  expect(el, 'the sticky Save bar').not.toBeNull()
  return el as HTMLElement
}

function typeIn(el: HTMLInputElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

/** The texts of the Save bar's alerts, in order. */
function barAlerts(main: HTMLElement): string[] {
  return within(barOf(main))
    .queryAllByRole('alert')
    .map((a) => (a.textContent ?? '').trim())
    .filter((t) => t !== '')
}

/** The page's PUTs to the switch route, in order. */
function sentSwitches(bff: ReturnType<typeof fakeBff>) {
  return bff.to('PUT', ENTRY_SWITCH)
}

/** The page's save bodies, in order. */
function sentSaves(bff: ReturnType<typeof fakeBff>) {
  return bff.to('PUT', ENTRY)
}

/** The first control of the cards: the n-cpu-moe number box (96.17). */
function firstCardControl(): HTMLElement {
  const el = document.getElementById(`${fieldId('n-cpu-moe')}-control`)
  expect(el, 'the first card control').not.toBeNull()
  return el as HTMLElement
}

// ── 96.14: the field on the entry page ──────────────────────────────────

test('96.14: the Enabled field sits after the Name clients select and before the split sentence', async () => {
  const { main } = await openEntry()
  const name = nameField(main)
  const sw = entrySwitch(main)
  const split = main.querySelector('#instance-profile-entry-split')
  expect(split, 'the split sentence is drawn').not.toBeNull()
  expect(
    name.compareDocumentPosition(sw) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the Switch after the name field',
  ).not.toBe(0)
  expect(
    sw.compareDocumentPosition(split!) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the split sentence after the Switch',
  ).not.toBe(0)
})

test('96.14: the Switch sits in a field row, labelled Enabled, in the control column', async () => {
  const { main } = await openEntry()
  const sw = entrySwitch(main)
  const field = sw.closest('.field') as HTMLElement | null
  expect(field, 'a .field row holds the Switch').not.toBeNull()
  expect(field!.querySelector('.field-label')?.textContent?.trim()).toBe(
    en('instance-profile-entry-enabled-label'),
  )
  expect(
    field!.querySelector('.field-control')?.contains(sw),
    'the Switch is in the control column',
  ).toBe(true)
})

test('96.14: the hint and the note sit under the Switch, and the Switch describes them after its state word', async () => {
  const { main } = await openEntry()
  const sw = entrySwitch(main)
  const hint = en('instance-profile-model-enabled-hint')
  const note = en('instance-profile-entry-enabled-note')
  const control = sw.closest('.field-control') as HTMLElement
  expect(control.textContent, 'the hint is drawn').toContain(hint)
  expect(control.textContent, 'the note is drawn').toContain(note)
  const texts = (sw.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent?.trim() ?? '')
  expect(texts.slice(-2), 'the hint, then the note').toEqual([hint, note])
  expect(
    [
      en('instance-profile-model-enabled-on'),
      en('instance-profile-model-enabled-off'),
    ],
    'the state word comes before them',
  ).toContain(texts[texts.length - 3])
})

test('96.14: an entry the read says is disabled shows an unchecked Switch and the Off word in its control column', async () => {
  const { main } = await openEntry({
    instanceProfileModelEntry: () =>
      reply(200, entryBody('r1', { enabled: false })),
  })
  const sw = entrySwitch(main)
  expect(sw.checked, 'unchecked').toBe(false)
  expect(
    (sw.closest('.field-control')?.textContent ?? '').includes(
      en('instance-profile-model-enabled-off'),
    ),
    'the Off word beside the Switch',
  ).toBe(true)
})

// ── 96.15: the Switch is not part of Save ───────────────────────────────

test('96.15: a toggle on a clean form does not mark the form unsaved', async () => {
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  expect(
    main.textContent,
    'a clean form shows no unsaved notice',
  ).not.toContain(en('save-unsaved'))
  fireEvent.click(entrySwitch(main))
  await quiet(bff)
  expect(sentSwitches(bff), 'the toggle wrote once').toHaveLength(1)
  expect(main.textContent, 'still no unsaved notice').not.toContain(
    en('save-unsaved'),
  )
})

test('96.15: a toggle keeps an unsaved edit and the Save bar still holds it', async () => {
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  typeIn(nameField(main), 'Qwen3-27B_cp02')
  expect(
    barOf(main).textContent,
    'the edit is unsaved (positive control)',
  ).toContain(en('save-unsaved'))
  fireEvent.click(entrySwitch(main))
  await quiet(bff)
  expect(nameField(main).value, 'the edit is kept').toBe('Qwen3-27B_cp02')
  expect(barOf(main).textContent, 'the bar still holds it').toContain(
    en('save-unsaved'),
  )
})

test('96.15: Discard after a toggle undoes the edit and leaves the Switch in its new state', async () => {
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  typeIn(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(entrySwitch(main))
  await quiet(bff)
  fireEvent.click(
    within(barOf(main)).getByRole('button', { name: en('save-discard') }),
  )
  await quiet(bff)
  expect(nameField(main).value, 'Discard undoes the name edit').toBe(NAME)
  expect(entrySwitch(main).checked, 'the toggle is not undone').toBe(false)
})

test('96.15: the next Save sends the revision the page read after the toggle, and no enabled key', async () => {
  const { main, bff } = await openEntry({
    instanceProfileModelEntry: (_p, _m, n) =>
      reply(200, entryBody(n === 1 ? 'r1' : 'r-after-switch')),
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  fireEvent.click(entrySwitch(main))
  await waitFor(() =>
    expect(
      bff.to('GET', ENTRY),
      'the entry read again after the toggle',
    ).toHaveLength(2),
  )
  await quiet(bff)
  typeIn(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(
    within(barOf(main)).getByRole('button', { name: en('save-button') }),
  )
  await waitFor(() => expect(sentSaves(bff)).toHaveLength(1))
  const body = sentSaves(bff)[0]!.body as {
    revision: string
    values: Record<string, unknown>
  }
  expect(body.revision, 'the revision the page read after the toggle').toBe(
    'r-after-switch',
  )
  expect(
    Object.keys(body.values),
    'the Switch key is never sent back',
  ).not.toContain('enabled')
})

// ── 96.16: status, offer and refusals ───────────────────────────────────

test('96.16: while the write is out the status says Disabling {name}, and at the answer {name} is disabled', async () => {
  const answer = held()
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: (_b, _p, _e, _n, init) => answer.answer(init),
  })
  fireEvent.click(entrySwitch(main))
  const pending = en('instance-profile-model-disabling', NAME)
  expect(main.textContent, 'the pending words').toContain(pending)
  answer.resolve(reply(200, { running: [], notConverged: [] }))
  await quiet(bff)
  expect(main.textContent, 'the done words').toContain(
    en('instance-profile-model-disabled-done', NAME),
  )
})

test('96.16: a write that answers a running instance draws the restart offer after the Switch, not in the Save bar', async () => {
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: () =>
      reply(200, { running: ['default'], notConverged: [] }),
  })
  const sw = entrySwitch(main)
  fireEvent.click(sw)
  await quiet(bff)
  const offer = within(main).getByRole('button', {
    name: en('restart-offer-button', 'default'),
  })
  expect(barOf(main).contains(offer), "the offer is not the bar's").toBe(false)
  expect(before(sw, offer), 'the offer comes after the Switch').toBe(true)
})

test('96.16: a refused write puts the focus back on the Switch', async () => {
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: () => reply(500, { key: 'x', args: [] }),
  })
  const sw = entrySwitch(main)
  sw.focus()
  fireEvent.click(sw)
  await quiet(bff)
  expect(document.activeElement, 'the focus back on the Switch').toBe(sw)
  expect(sw.checked, 'restored to the last read state').toBe(true)
})

test('96.16: a 403 shows the session-revoked text every write shows, and restores the Switch', async () => {
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  fireEvent.click(entrySwitch(main))
  await quiet(bff)
  expect(entrySwitch(main).checked, 'restored').toBe(true)
  expect(within(main).getByRole('alert').textContent).toContain(
    en('session-revoked'),
  )
})

test('96.16: a 409 instance-profile-model-several shows its readable words, not the raw key', async () => {
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: () =>
      reply(409, { key: 'instance-profile-model-several', args: [SHADOW] }),
  })
  fireEvent.click(entrySwitch(main))
  await quiet(bff)
  const alert = within(main).getByRole('alert').textContent ?? ''
  expect(alert, 'the readable words').toContain(
    en('api-instance-profile-model-several'),
  )
  expect(alert, 'no raw key').not.toContain('instance-profile-model-several')
})

test('96.16: a 404 on the write shows the entry-not-found state of the page, with no form', async () => {
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: () =>
      reply(404, { key: 'no-instance-profile-model', args: [] }),
  })
  fireEvent.click(entrySwitch(main))
  await quiet(bff)
  // The model's own name is given first, so only the rest of the sentence is
  // pinned: the profile's name and the words around it.
  expect(main.textContent, 'the not-found words').toContain(
    en('instance-profile-entry-missing', '', 'Coder'),
  )
  expect(within(main).queryByRole('switch'), 'the form is gone').toBeNull()
})

// ── 96.17: heading outline and focus order ──────────────────────────────

test('96.17: the head tab order is the back link, the name field, the Switch, the split links, Copy settings, then the cards', async () => {
  // The copy control is drawn only when another entry exists (86.28): the
  // record lists a second configuration beside this one.
  const { main } = await openEntry({
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'default',
        models: [
          { id: SHADOW, keys: 10 },
          { id: '4a5b6c7d', keys: 10 },
        ],
        usedBy: [],
        revision: 'r1',
      }),
  })
  const back = within(main).getByRole('link', {
    name: en('instance-profile-entry-back', 'Coder'),
  })
  const sw = entrySwitch(main)
  const splitLink = main.querySelector<HTMLElement>(
    '#instance-profile-entry-split a',
  )
  const copy = within(main).getByRole('button', {
    name: en('instance-profile-entry-copy-open'),
  })
  const stops = [
    ...main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea',
    ),
  ]
  const order = [back, nameField(main), sw, splitLink, copy, firstCardControl()]
  const at = order.map((el) => stops.indexOf(el as HTMLElement))
  expect(
    at.every((i) => i >= 0),
    'each stop is in the tab order',
  ).toBe(true)
  expect(at, 'in the order the brief names').toEqual(
    [...at].sort((a, b) => a - b),
  )
})

test('96.17: the Switch adds no heading, and the outline is the same after a toggle', async () => {
  const headings = (m: HTMLElement) =>
    [...m.querySelectorAll('h1, h2, h3, h4, h5, h6')].map(
      (h) => h.textContent?.trim() ?? '',
    )
  const { main, bff } = await openEntry({
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  const before = headings(main)
  const sw = entrySwitch(main)
  expect(
    sw.closest('.field')?.querySelectorAll('h1, h2, h3, h4, h5, h6').length,
  ).toBe(0)
  fireEvent.click(sw)
  await quiet(bff)
  expect(headings(main), 'the same headings').toEqual(before)
})

// ── 96.18: the disabled page ────────────────────────────────────────────

test('96.18: a disabled entry keeps its form editable, and its Save sends as it does today', async () => {
  const { main, bff } = await openEntry({
    instanceProfileModelEntry: () =>
      reply(200, entryBody('r1', { enabled: false })),
  })
  expect(nameField(main).disabled, 'the name field is editable').toBe(false)
  typeIn(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(
    within(barOf(main)).getByRole('button', { name: en('save-button') }),
  )
  await waitFor(() => expect(sentSaves(bff)).toHaveLength(1))
})

test('96.18: a disabled entry adds no banner: the hint shows once, and the title and the h1 are the same as an enabled entry', async () => {
  const hint = en('instance-profile-model-enabled-hint')
  const snapshot = async (enabled: boolean) => {
    const { main } = await openEntry({
      instanceProfileModelEntry: () =>
        reply(200, entryBody('r1', enabled ? {} : { enabled: false })),
    })
    const h1 = main.querySelector('h1')?.textContent ?? ''
    const shown = main.textContent?.split(hint).length ?? 0
    const title = document.title
    cleanup()
    return { h1, title, shown }
  }
  const on = await snapshot(true)
  const off = await snapshot(false)
  expect(off.shown - 1, 'the hint is drawn once, in the field').toBe(1)
  expect(off.title, 'the title does not change').toBe(on.title)
  expect(off.h1, 'the h1 does not change').toBe(on.h1)
})

// ── 96.19: Used by, on the model profile page ───────────────────────────

const MODEL = MODEL_PROFILE_ID
const PROFILE_NAMES = {
  server: {},
  instance: { coder: 'Coder', edge: 'Edge' },
  model: { [MODEL]: 'Qwen3-27B' },
}

/** One configuration of the model, as GET /api/profiles/model/{id} lists it. */
function shadow(
  profile: string,
  profileName: string,
  id: string,
  name: string,
  extra: Record<string, unknown> = {},
) {
  return { profile, profileName, id, name, ...extra }
}

/** The model profile page with `shadows` and `usedBy` as its reply lists them. */
async function usedByPage(shadows: unknown[], usedBy: string[] = ['coder']) {
  startAt(`#/profiles/model/${MODEL}`)
  const bff = fakeBff({
    instances: INSTANCES,
    profileNames: PROFILE_NAMES,
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc({}, { revision: 'r1', usedBy, shadows }),
        enabled: undefined,
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await screen.findByRole('heading', { level: 1 })
  await waitFor(() =>
    expect(
      main.querySelector(
        'section[aria-labelledby="model-profile-used-by-title"] table',
      ),
      'the Used by table',
    ).not.toBeNull(),
  )
  await quiet(bff)
  const section = main.querySelector<HTMLElement>(
    'section[aria-labelledby="model-profile-used-by-title"]',
  )!
  return { bff, main, section }
}

const TAG = en('instance-profile-model-disabled-tag')

test('96.19: a disabled configuration reads with the (disabled) tag inside its one link', async () => {
  const { section } = await usedByPage([
    shadow('coder', 'Coder', '5e6f7a8b', 'Qwen3-27B', { enabled: true }),
    shadow('coder', 'Coder', '9c0d1e2f', 'Qwen3-27B_cp01', { enabled: false }),
  ])
  const links = [
    ...section.querySelectorAll<HTMLAnchorElement>(
      'table.used-by tbody tr td:first-child > a',
    ),
  ]
  const link = links.find((a) => a.textContent?.includes('Qwen3-27B_cp01'))
  expect(link, 'the disabled configuration is a row').toBeDefined()
  expect(
    (link!.textContent ?? '').replace(/\s+/g, ' ').trim(),
    'the tag is in the same link text',
  ).toBe(`Qwen3-27B_cp01 ${TAG}`)
  expect(link!.getAttribute('href')).toBe(
    instanceProfileModelHref('coder', '9c0d1e2f'),
  )
})

test('96.19: the disabled row is muted as a whole, and an enabled row is not', async () => {
  const { section } = await usedByPage([
    shadow('coder', 'Coder', '5e6f7a8b', 'Qwen3-27B', { enabled: true }),
    shadow('coder', 'Coder', '9c0d1e2f', 'Qwen3-27B_cp01', { enabled: false }),
  ])
  const rows = [
    ...section.querySelectorAll<HTMLTableRowElement>('table.used-by tbody tr'),
  ]
  expect(
    rows[1]!.getAttribute('data-enabled'),
    'the disabled row is marked',
  ).toBe('false')
  expect(
    rows[0]!.getAttribute('data-enabled'),
    'the enabled row is not',
  ).not.toBe('false')
})

test('96.19: the Used by table holds no Switch', async () => {
  const { section } = await usedByPage([
    shadow('coder', 'Coder', '9c0d1e2f', 'Qwen3-27B_cp01', { enabled: false }),
  ])
  expect(
    section.querySelector('input[type="checkbox"], [role="switch"]'),
    'no switch in the table',
  ).toBeNull()
})

test('96.19: a disabled configuration still blocks Delete, and the reason text is unchanged', async () => {
  const { main } = await usedByPage(
    [
      shadow('coder', 'Coder', '9c0d1e2f', 'Qwen3-27B_cp01', {
        enabled: false,
      }),
    ],
    ['coder'],
  )
  const del = within(main).getByRole('button', {
    name: en('model-profile-delete'),
  })
  expect(del.getAttribute('aria-disabled'), 'Delete waits').toBe('true')
  const reason = document.getElementById(
    del.getAttribute('aria-describedby') ?? '',
  )
  expect(reason?.textContent, 'the reason is the brief 93 text').toBe(
    en('model-profile-delete-blocked'),
  )
})

// ── 96.20: a missing or odd flag reads as on ────────────────────────────

test('96.20: a Used by configuration with no enabled key reads as enabled: no tag, not muted', async () => {
  // The positive control: the disabled row beside it carries the tag, which
  // the page does not draw yet, so this test is red until 96.19 is.
  const { section } = await usedByPage([
    shadow('coder', 'Coder', '9c0d1e2f', 'Qwen3-27B_cp01', { enabled: false }),
    shadow('coder', 'Coder', '5e6f7a8b', 'Qwen3-27B'),
  ])
  const rows = [...section.querySelectorAll('table.used-by tbody tr')]
  expect(
    rows[0]!.textContent ?? '',
    'the control: the disabled row has the tag',
  ).toContain(TAG)
  const tr = rows[1]!
  expect(tr.textContent ?? '', 'no tag').not.toContain(TAG)
  expect(tr.getAttribute('data-enabled'), 'not muted').not.toBe('false')
})

test('96.20: a Used by configuration whose enabled flag is not a boolean reads as enabled, with no crash', async () => {
  // The positive control: the disabled row first, which must carry the tag.
  const { section } = await usedByPage([
    shadow('coder', 'Coder', '9c0d1e2f', 'Qwen3-27B_cp01', { enabled: false }),
    shadow('coder', 'Coder', '5e6f7a8b', 'Qwen3-27B', { enabled: 'false' }),
    shadow('coder', 'Coder', '4a5b6c7d', 'Gemma3-4B', { enabled: null }),
  ])
  const rows = [...section.querySelectorAll('table.used-by tbody tr')]
  expect(rows, 'all three rows are drawn').toHaveLength(3)
  expect(
    rows[0]!.textContent ?? '',
    'the control: the disabled row has the tag',
  ).toContain(TAG)
  for (const tr of rows.slice(1)) {
    expect(tr.textContent ?? '', 'no tag').not.toContain(TAG)
    expect(tr.getAttribute('data-enabled'), 'not muted').not.toBe('false')
  }
})

test('96.20: the entry page reads a missing enabled key as enabled: the Switch is checked with the On word', async () => {
  const { main } = await openEntry()
  const sw = entrySwitch(main)
  expect(sw.checked, 'checked').toBe(true)
  expect(
    (sw.closest('.field-control')?.textContent ?? '').includes(
      en('instance-profile-model-enabled-on'),
    ),
  ).toBe(true)
})

test('96.20: the entry page reads a non-boolean enabled flag as enabled, and still draws the form', async () => {
  const { main } = await openEntry({
    instanceProfileModelEntry: () =>
      reply(200, entryBody('r1', { enabled: 'false' })),
  })
  expect(entrySwitch(main).checked, 'reads as on').toBe(true)
  expect(nameField(main).value, 'the form is drawn').toBe(NAME)
})

// ── 96.21: the model profiles list is not changed (a day-one guard) ─────

test('96.21: the model profiles list names the instance profile and shows no (disabled) tag', async () => {
  // A day-one guard: the list reads usedBy, not the configurations, so a
  // disabled configuration changes nothing there. The positive control is the
  // instance profile's name, which the list must show.
  const bff = fakeBff({
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    modelProfiles: [
      {
        id: MODEL,
        engine: 'llama.cpp',
        engineAvailable: true,
        usedBy: [PROFILE],
        model: '/m/Qwen3-27B.gguf',
      },
    ],
    profileNames: { ...NAMES, model: { [MODEL]: 'Qwen3-27B' } },
  })
  startAt('#/profiles/model')
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByText('Coder')
  expect(main.textContent ?? '', 'no disabled tag on the list').not.toContain(
    TAG,
  )
  await quiet(bff)
})

// ── The re-read after a toggle rebases as a stale revision does (41, 96.15) ──

/** The entry as the page loaded it: one number the tests change elsewhere. */
const LOADED = { 'n-cpu-moe': '10' }

/** The n-cpu-moe number box of the entry (the card control). */
function moeBox(): HTMLInputElement {
  return firstCardControl() as HTMLInputElement
}

test('96.15 (re-read): a re-read that changed a value elsewhere keeps the unsaved edit, names the clash, and the next Save sends the edit on the fresh revision', async () => {
  const { main, bff } = await openEntry({
    instanceProfileModelEntry: (_p, _m, n) =>
      reply(
        200,
        n === 1
          ? entryBody('r1', {}, LOADED)
          : entryBody('r-other', {}, { 'n-cpu-moe': '14' }),
      ),
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  typeIn(moeBox(), '12')
  fireEvent.click(entrySwitch(main))
  await waitFor(() =>
    expect(bff.to('GET', ENTRY), 'the entry read again').toHaveLength(2),
  )
  await quiet(bff)
  expect(moeBox().value, 'the unsaved edit is kept').toBe('12')
  expect(barAlerts(main), 'the clash is named as the rebase names it').toEqual([
    en('save-rebased-clash', en('model-profile-moe-cpu-layers')),
  ])
  fireEvent.click(
    within(barOf(main)).getByRole('button', { name: en('save-button') }),
  )
  await waitFor(() => expect(sentSaves(bff)).toHaveLength(1))
  const body = sentSaves(bff)[0]!.body as {
    revision: string
    values: Record<string, unknown>
  }
  expect(body.revision, 'the fresh revision').toBe('r-other')
  expect(body.values['n-cpu-moe'], 'the user edit, on the fresh values').toBe(
    '12',
  )
})

test('96.15 (re-read): a re-read that changed a value elsewhere, with no edit, shows the fresh value and the rebase note', async () => {
  const { main, bff } = await openEntry({
    instanceProfileModelEntry: (_p, _m, n) =>
      reply(
        200,
        n === 1
          ? entryBody('r1', {}, LOADED)
          : entryBody('r-other', {}, { 'n-cpu-moe': '14' }),
      ),
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  fireEvent.click(entrySwitch(main))
  await waitFor(() =>
    expect(bff.to('GET', ENTRY), 'the entry read again').toHaveLength(2),
  )
  await quiet(bff)
  expect(moeBox().value, 'the fresh value shows').toBe('14')
  expect(barAlerts(main), 'the rebase note').toEqual([en('save-rebased')])
})

test('96.15 (re-read): a re-read that lands while a Save is in flight does not put its older revision back', async () => {
  const late = deferred()
  const { main, bff } = await openEntry({
    instanceProfileModelEntry: (_p, _m, n) =>
      n === 1 ? reply(200, entryBody('r1', {}, LOADED)) : late.promise,
    instanceProfileModelSave: () =>
      reply(200, { revision: 'r-save', running: [], notConverged: [] }),
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  fireEvent.click(entrySwitch(main))
  await waitFor(() =>
    expect(bff.to('GET', ENTRY), 'the re-read is out').toHaveLength(2),
  )
  typeIn(moeBox(), '12')
  fireEvent.click(
    within(barOf(main)).getByRole('button', { name: en('save-button') }),
  )
  await waitFor(() => expect(sentSaves(bff)).toHaveLength(1))
  await quiet(bff)
  late.resolve(reply(200, entryBody('r-switch', {}, LOADED)))
  await quiet(bff)
  typeIn(moeBox(), '13')
  fireEvent.click(
    within(barOf(main)).getByRole('button', { name: en('save-button') }),
  )
  await waitFor(() => expect(sentSaves(bff)).toHaveLength(2))
  expect(
    (sentSaves(bff)[1]!.body as { revision: string }).revision,
    'the next Save sends the revision the Save left, not the older re-read',
  ).toBe('r-save')
})

test('96.15 (re-read): a re-read that fails with a server error shows the rebase-failed alert, with Reload', async () => {
  const { main, bff } = await openEntry({
    instanceProfileModelEntry: (_p, _m, n) =>
      n === 1
        ? reply(200, entryBody('r1', {}, LOADED))
        : reply(500, { key: 'x', args: [] }),
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  fireEvent.click(entrySwitch(main))
  await quiet(bff)
  expect(barAlerts(main), 'the rebase-failed alert').toEqual([
    en('save-rebase-failed'),
  ])
  expect(
    within(barOf(main)).getByRole('button', { name: en('save-reload') }),
    'Reload offered',
  ).toBeDefined()
})

test('96.15 (re-read): a re-read answered signed out shows the session-ended alert with Sign in', async () => {
  const { main, bff } = await openEntry({
    instanceProfileModelEntry: (_p, _m, n) =>
      n === 1
        ? reply(200, entryBody('r1', {}, LOADED))
        : reply(401, { key: 'session-required', args: [] }),
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  fireEvent.click(entrySwitch(main))
  await quiet(bff)
  expect(barAlerts(main), 'the session alert').toEqual([
    en('session-ended-retry'),
  ])
  expect(
    within(barOf(main)).getByRole('button', { name: en('session-sign-in') }),
    'Sign in offered',
  ).toBeDefined()
})

test('96.15 (re-read): a switch on a clean form whose re-read returns the same values shows no rebase note, and keeps its own status line', async () => {
  const { main, bff } = await openEntry({
    instanceProfileModelEntry: (_p, _m, n) =>
      reply(200, entryBody(n === 1 ? 'r1' : 'r-same', {}, LOADED)),
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  fireEvent.click(entrySwitch(main))
  await waitFor(() =>
    expect(bff.to('GET', ENTRY), 'the entry read again').toHaveLength(2),
  )
  await quiet(bff)
  expect(barAlerts(main), 'no rebase note for an unchanged read').toEqual([])
  expect(main.textContent, 'the switch status stays').toContain(
    en('instance-profile-model-disabled-done', NAME),
  )
})

test('96.15 (re-read): a switch with an unsaved edit and an unchanged re-read keeps the edit, its field error and the form state, and the next Save sends the fresh revision', async () => {
  const { main, bff } = await openEntry({
    instanceProfileModelEntry: (_p, _m, n) =>
      reply(200, entryBody(n === 1 ? 'r1' : 'r-same', {}, LOADED)),
    instanceProfileModelSave: () =>
      reply(200, { revision: 'r-entry-2', running: [], notConverged: [] }),
    instanceProfileEntryEnabled: () =>
      reply(200, { running: [], notConverged: [] }),
  })
  typeIn(moeBox(), '-1')
  fireEvent.click(
    within(barOf(main)).getByRole('button', { name: en('save-button') }),
  )
  await quiet(bff)
  // The positive control: the refused field is marked before the switch.
  expect(
    moeBox().getAttribute('aria-invalid'),
    'the control: the field is marked',
  ).toBe('true')
  typeIn(moeBox(), '12')
  fireEvent.click(entrySwitch(main))
  await waitFor(() =>
    expect(bff.to('GET', ENTRY), 'the entry read again').toHaveLength(2),
  )
  await quiet(bff)
  expect(moeBox().value, 'the unsaved edit is kept').toBe('12')
  expect(barAlerts(main), 'no rebase note for an unchanged read').toEqual([])
  fireEvent.click(
    within(barOf(main)).getByRole('button', { name: en('save-button') }),
  )
  await waitFor(() => expect(sentSaves(bff)).toHaveLength(1))
  const body = sentSaves(bff)[0]!.body as {
    revision: string
    values: Record<string, unknown>
  }
  expect(body.revision, 'the fresh revision of the re-read').toBe('r-same')
  expect(body.values['n-cpu-moe'], 'the edit').toBe('12')
})
