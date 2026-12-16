// Brief 96, sub-slice A (fe/briefs/96-configuration-enabled.md, criteria 96.1
// to 96.9, 96.12 and 96.13): each configuration of an instance profile has a
// Switch in the Configurations table, written at once. The Switch is a native
// checkbox with role switch, named "Serve {name}", its word (On / Off) beside
// it; the write goes through setEntryEnabled (entryEnabled.ts, a stub until the
// coder builds it); a refusal puts the Switch back. One behaviour per test; the
// name cites the criterion. 96.10 (320 px), 96.11 (dark and forced colours) and
// the muted colour of 96.8 are CSS and sit in the UX check, not here.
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
import { held } from './test/bff.ts'
import { instanceProfileHref, instanceProfileModelHref } from './route.ts'
import {
  accName,
  before,
  en,
  fakeBff,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'coder'
const SOURCE = '1ffa699d' // a model profile, named Qwen3-27B
const OTHER = '3c8d52be' // a model profile, named Gemma3-4B
/** Three configurations of PROFILE: two of SOURCE, one of OTHER. */
const ENTRY_A = '5e6f7a8b' // named Qwen3-27B
const ENTRY_B = '9c0d1e2f' // named Qwen3-27B_cp01
const ENTRY_C = '4a5b6c7d' // named Gemma3-4B

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Coder' },
  model: { [SOURCE]: 'Qwen3-27B', [OTHER]: 'Gemma3-4B' },
}

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE, OTHER], usedBy: [] },
]

function poolRow(id: string): ModelProfile {
  return {
    id,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: `/m/${id}.gguf`,
  }
}

const MODEL_POOL: ModelProfile[] = [poolRow(SOURCE), poolRow(OTHER)]

/** A row of the record: a configuration, its name, and its switch's state
 *  when the reply says it (absent is enabled, 96.2 and 96.20). */
type Row = {
  id: string
  name: string
  shadowOf: { id: string; name: string | null }
  keys: number
  enabled?: boolean
}

function row(
  id: string,
  name: string,
  original: string,
  enabled?: boolean,
): Row {
  const r: Row = {
    id,
    name,
    shadowOf: { id: original, name: NAMES.model[original] ?? null },
    keys: 0,
  }
  if (enabled !== undefined) r.enabled = enabled
  return r
}

const BASE_ROWS: Row[] = [
  row(ENTRY_A, 'Qwen3-27B', SOURCE),
  row(ENTRY_B, 'Qwen3-27B_cp01', SOURCE),
  row(ENTRY_C, 'Gemma3-4B', OTHER),
]

function doc(rows: unknown[]): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: rows,
    usedBy: [],
    revision: 'r1',
  }
}

const ENTRY_PATH = (entry: string) =>
  `/api/profiles/instance/${PROFILE}/models/${entry}/enabled`

beforeEach(() => startAt(instanceProfileHref(PROFILE)))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The page on PROFILE, quiet, with the record and names the test gives. */
async function loaded(rows: unknown[] = BASE_ROWS, options: BffOptions = {}) {
  const bff = fakeBff({
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
    instanceProfile: () => reply(200, doc(rows)),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  return { bff, main }
}

/** The section that holds the Configurations table. */
async function section(main: HTMLElement): Promise<HTMLElement> {
  await waitFor(() =>
    expect(main.querySelector('table.instance-profile-models')).not.toBeNull(),
  )
  const s = main
    .querySelector('table.instance-profile-models')!
    .closest('section')
  expect(s, 'the table sits in a section').not.toBeNull()
  return s as HTMLElement
}

/** The table's body rows, in order. */
function bodyRows(s: HTMLElement): HTMLTableRowElement[] {
  const table = s.querySelector('table')
  expect(table, 'the section holds its table').not.toBeNull()
  return [...table!.tBodies[0].rows]
}

/** The body row whose configuration link reads `name`. */
function rowNamed(s: HTMLElement, name: string): HTMLTableRowElement {
  const tr = bodyRows(s).find(
    (r) =>
      r.querySelector('a') !== null && accName(r.querySelector('a')!) === name,
  )
  expect(tr, `a row named ${name}`).toBeDefined()
  return tr!
}

/** The Switch of a row, by its name: "Serve {name}" (96.2). */
function switchOf(tr: HTMLElement, name: string): HTMLInputElement {
  return within(tr).getByRole('switch', {
    name: en('instance-profile-model-enabled-switch', name),
  }) as HTMLInputElement
}

/** The PUTs the page sent to the switch routes, in order. */
function sentSwitches(bff: ReturnType<typeof fakeBff>) {
  return bff.calls.filter(
    (c) => c.method === 'PUT' && c.path.endsWith('/enabled'),
  )
}

/** The status line of the section holding `wanted`. */
function statusOf(s: HTMLElement, wanted: string): HTMLElement {
  const status = within(s).getByText(wanted).closest('[role="status"]')
  expect(status, `${wanted}: in the section's status line`).not.toBeNull()
  return status as HTMLElement
}

// ── 96.1: the column ────────────────────────────────────────────────────

test('96.1: the Enabled column heads the table after Placement, as a column head', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const heads = within(s.querySelector('table') as HTMLElement).getAllByRole(
    'columnheader',
  )
  const names = heads.map((h) => h.textContent?.trim() ?? '')
  const at = names.indexOf(en('instance-profile-models-column-enabled'))
  expect(at, 'the Enabled head is there').toBeGreaterThanOrEqual(0)
  expect(at, 'it sits right after Placement').toBe(
    names.indexOf(en('instance-profile-models-column-placement')) + 1,
  )
  expect(heads[at].getAttribute('scope'), 'a column head').toBe('col')
})

test('96.1: each configuration row holds exactly one Switch in the DOM, no hidden duplicate', async () => {
  const { main } = await loaded()
  const s = await section(main)
  for (const tr of bodyRows(s)) {
    expect(
      within(tr).getAllByRole('switch'),
      'one switch per row',
    ).toHaveLength(1)
  }
  expect(
    s.querySelectorAll('input[role="switch"]'),
    'one per row, the table holds no other',
  ).toHaveLength(bodyRows(s).length)
})

// ── 96.2: the Switch and its word ───────────────────────────────────────

test('96.2: the Switch is a native checkbox, checked when the entry carries no enabled key', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const sw = switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B')
  expect(sw.tagName, 'an input').toBe('INPUT')
  expect(sw.type, 'a checkbox, with role switch').toBe('checkbox')
  expect(sw.checked, 'absent reads as enabled').toBe(true)
})

test('96.2: a disabled entry is an unchecked Switch whose word reads Off, hidden from assistive tech', async () => {
  const { main } = await loaded([
    row(ENTRY_A, 'Qwen3-27B', SOURCE, false),
    row(ENTRY_B, 'Qwen3-27B_cp01', SOURCE),
    row(ENTRY_C, 'Gemma3-4B', OTHER),
  ])
  const s = await section(main)
  const tr = rowNamed(s, 'Qwen3-27B')
  expect(switchOf(tr, 'Qwen3-27B').checked, 'unchecked').toBe(false)
  const word = within(tr).getByText(en('instance-profile-model-enabled-off'))
  expect(word.getAttribute('aria-hidden'), 'the role carries the state').toBe(
    'true',
  )
})

test('96.2: an enabled entry carries the word On beside its Switch', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const tr = rowNamed(s, 'Qwen3-27B')
  expect(
    within(tr).getByText(en('instance-profile-model-enabled-on')),
    'the word of an enabled row',
  ).toBeDefined()
  expect(
    within(tr).queryByText(en('instance-profile-model-enabled-off')),
    'no Off word on an enabled row',
  ).toBeNull()
})

test('96.2: the Switch name is Serve plus the row name, and does not change with the state', async () => {
  const { main } = await loaded([
    row(ENTRY_A, 'Qwen3-27B', SOURCE, false),
    row(ENTRY_B, 'Qwen3-27B_cp01', SOURCE, true),
    row(ENTRY_C, 'Gemma3-4B', OTHER),
  ])
  const s = await section(main)
  expect(
    switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B').checked,
    'the disabled one is found by its name',
  ).toBe(false)
  expect(
    switchOf(rowNamed(s, 'Qwen3-27B_cp01'), 'Qwen3-27B_cp01').checked,
    'and so is the enabled one',
  ).toBe(true)
})

// ── 96.3: keyboard ──────────────────────────────────────────────────────

test('96.3: in a row Tab reaches the name link, the Model link, the Switch, then the copy and the minus', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const tr = rowNamed(s, 'Qwen3-27B')
  const stops = [...tr.querySelectorAll<HTMLElement>('a[href], input, button')]
  // The 90.12 fold nests the Model link in the first cell as well, so the
  // order is pinned, not the count: the links, then the Switch right after the
  // Model cell's link, then the copy and the minus.
  const sw = switchOf(tr, 'Qwen3-27B')
  const at = stops.indexOf(sw)
  expect(at, 'the Switch is among the row stops').toBeGreaterThan(1)
  expect(
    stops.slice(0, at).every((el) => el.tagName === 'A'),
    'the links come first, the name link at the head',
  ).toBe(true)
  expect(stops[0], 'the name link first').toBe(tr.cells[0].querySelector('a'))
  expect(stops[at - 1], 'the Switch right after the Model link').toBe(
    tr.cells[1].querySelector('a'),
  )
  expect(
    stops.slice(at + 1).map((el) => el.tagName),
    'the copy icon, then the minus',
  ).toEqual(['BUTTON', 'BUTTON'])
})

test('96.3: Enter on the Switch does nothing: no write, the state stays', async () => {
  const { main, bff } = await loaded()
  const s = await section(main)
  const sw = switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B')
  fireEvent.keyDown(sw, { key: 'Enter', code: 'Enter' })
  await quiet(bff)
  expect(sentSwitches(bff), 'no write sent').toHaveLength(0)
  expect(sw.checked, 'still on').toBe(true)
})

test('96.3: after a write the focus stays on the same Switch', async () => {
  const { main, bff } = await loaded()
  const s = await section(main)
  const sw = switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B')
  sw.focus()
  fireEvent.click(sw)
  await quiet(bff)
  expect(document.activeElement, 'the same Switch keeps the focus').toBe(sw)
})

// ── 96.4: the write ─────────────────────────────────────────────────────

test('96.4: a toggle shows the asked state at once, before the answer', async () => {
  const answer = held()
  const { main } = await loaded(undefined, {
    instanceProfileEntryEnabled: (_body, _p, _e, _n, init) =>
      answer.answer(init),
  })
  const s = await section(main)
  const sw = switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B')
  fireEvent.click(sw)
  expect(sw.checked, 'the asked state, not yet answered').toBe(false)
  answer.resolve(reply(200, { running: [], notConverged: [] }))
})

test('96.4: the Switch is aria-disabled while the write is out and clears when it is answered', async () => {
  const answer = held()
  const { main, bff } = await loaded(undefined, {
    instanceProfileEntryEnabled: (_body, _p, _e, _n, init) =>
      answer.answer(init),
  })
  const s = await section(main)
  const sw = switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B')
  fireEvent.click(sw)
  expect(sw.getAttribute('aria-disabled'), 'held while out').toBe('true')
  answer.resolve(reply(200, { running: [], notConverged: [] }))
  await quiet(bff)
  expect(sw.getAttribute('aria-disabled'), 'clear once answered').not.toBe(
    'true',
  )
})

test('96.4: one toggle sends one write, to that configuration only', async () => {
  const { main, bff } = await loaded()
  const s = await section(main)
  fireEvent.click(switchOf(rowNamed(s, 'Qwen3-27B_cp01'), 'Qwen3-27B_cp01'))
  await quiet(bff)
  expect(
    sentSwitches(bff).map((c) => c.path),
    'one PUT, for the entry toggled',
  ).toEqual([ENTRY_PATH(ENTRY_B)])
  expect(sentSwitches(bff)[0]?.body, 'the flag asked').toEqual({
    enabled: false,
  })
})

test('96.4: while one write is out, another row’s Switch stays usable and sends its own write', async () => {
  const answer = held()
  const { main, bff } = await loaded(undefined, {
    instanceProfileEntryEnabled: (_body, _p, entry, _n, init) =>
      entry === ENTRY_A
        ? answer.answer(init)
        : reply(200, { running: [], notConverged: [] }),
  })
  const s = await section(main)
  const a = switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B')
  const c = switchOf(rowNamed(s, 'Gemma3-4B'), 'Gemma3-4B')
  fireEvent.click(a)
  expect(c.getAttribute('aria-disabled'), 'the other row is not held').not.toBe(
    'true',
  )
  fireEvent.click(c)
  await quiet(bff)
  expect(
    sentSwitches(bff).map((x) => x.path),
    'the second row sent its own write',
  ).toEqual([ENTRY_PATH(ENTRY_A), ENTRY_PATH(ENTRY_C)])
  answer.resolve(reply(200, { running: [], notConverged: [] }))
})

test('96.4: a second toggle of a row whose write is out sends nothing', async () => {
  const answer = held()
  const { main, bff } = await loaded(undefined, {
    instanceProfileEntryEnabled: (_body, _p, _e, _n, init) =>
      answer.answer(init),
  })
  const s = await section(main)
  const sw = switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B')
  fireEvent.click(sw)
  fireEvent.click(sw)
  answer.resolve(reply(200, { running: [], notConverged: [] }))
  await quiet(bff)
  expect(
    sentSwitches(bff),
    'the second toggle waits, no second write',
  ).toHaveLength(1)
})

// ── 96.5: status ────────────────────────────────────────────────────────

test('96.5: while the write is out the section status says Disabling {name}, then {name} is disabled', async () => {
  const answer = held()
  const { main, bff } = await loaded(undefined, {
    instanceProfileEntryEnabled: (_body, _p, _e, _n, init) =>
      answer.answer(init),
  })
  const s = await section(main)
  fireEvent.click(switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B'))
  const pending = en('instance-profile-model-disabling', 'Qwen3-27B')
  expect(statusOf(s, pending).textContent, 'while out').toBe(pending)
  answer.resolve(reply(200, { running: [], notConverged: [] }))
  await quiet(bff)
  const done = en('instance-profile-model-disabled-done', 'Qwen3-27B')
  expect(statusOf(s, done).textContent, 'at the answer').toBe(done)
})

test('96.5: the word beside the Switch is not a live region', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const word = within(rowNamed(s, 'Qwen3-27B')).getByText(
    en('instance-profile-model-enabled-on'),
  )
  expect(
    word.closest('[aria-live], [role="status"], [role="alert"]'),
    'the status is announced once, by the section line',
  ).toBeNull()
})

// ── 96.6: the restart offer ─────────────────────────────────────────────

test('96.6: a write that answers a running instance draws the restart offer right after the status line', async () => {
  const { main, bff } = await loaded(undefined, {
    instanceProfileEntryEnabled: () =>
      reply(200, { running: ['default'], notConverged: [] }),
  })
  const s = await section(main)
  fireEvent.click(switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B'))
  await quiet(bff)
  const offer = within(main).getByRole('button', {
    name: en('restart-offer-button', 'default'),
  })
  const status = statusOf(
    s,
    en('instance-profile-model-disabled-done', 'Qwen3-27B'),
  )
  expect(before(status, offer), 'the offer comes after the status line').toBe(
    true,
  )
})

test('96.6: a write that answers no running instance draws no restart offer', async () => {
  const { main, bff } = await loaded()
  const s = await section(main)
  fireEvent.click(switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B'))
  await quiet(bff)
  expect(
    within(main).queryAllByRole('button', { name: /^Restart / }),
    'nothing running, so no offer',
  ).toHaveLength(0)
})

// ── 96.7: the row after the answer ──────────────────────────────────────

test('96.7: after the answer the table is not read again and the rows keep their order', async () => {
  const { main, bff } = await loaded()
  const s = await section(main)
  const readsBefore = bff.to('GET', `/api/profiles/instance/${PROFILE}`).length
  fireEvent.click(switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B'))
  await quiet(bff)
  expect(
    bff.to('GET', `/api/profiles/instance/${PROFILE}`).length,
    'no re-read of the table after the answer',
  ).toBe(readsBefore)
  expect(
    bodyRows(s).map((r) => accName(r.querySelector('a')!)),
    'the file order stands',
  ).toEqual(['Qwen3-27B', 'Qwen3-27B_cp01', 'Gemma3-4B'])
})

// ── 96.8: a disabled row ────────────────────────────────────────────────

test('96.8: a disabled row keeps its name link, which goes to its page and names no state', async () => {
  const { main } = await loaded([
    row(ENTRY_A, 'Qwen3-27B', SOURCE),
    row(ENTRY_B, 'Qwen3-27B_cp01', SOURCE, false),
    row(ENTRY_C, 'Gemma3-4B', OTHER),
  ])
  const s = await section(main)
  const link = rowNamed(s, 'Qwen3-27B_cp01').querySelector('a')!
  expect(accName(link), 'the name, nothing about the state').toBe(
    'Qwen3-27B_cp01',
  )
  expect(link.getAttribute('href'), 'still the link to its page').toBe(
    instanceProfileModelHref(PROFILE, ENTRY_B),
  )
})

test('96.8: the row of a disabled configuration is marked on its tr, an enabled one is not', async () => {
  const { main } = await loaded([
    row(ENTRY_A, 'Qwen3-27B', SOURCE, false),
    row(ENTRY_B, 'Qwen3-27B_cp01', SOURCE),
    row(ENTRY_C, 'Gemma3-4B', OTHER),
  ])
  const s = await section(main)
  expect(
    rowNamed(s, 'Qwen3-27B').getAttribute('data-enabled'),
    'the disabled row carries data-enabled=false (muted by CSS)',
  ).toBe('false')
  expect(
    rowNamed(s, 'Qwen3-27B_cp01').getAttribute('data-enabled'),
    'the enabled row is not marked',
  ).not.toBe('false')
})

// ── 96.20: a flag that is not a boolean reads as on (brief 96 part B) ───

test('96.20: a row whose enabled flag is not a boolean reads as on: checked, no Off word, not marked', async () => {
  const { main } = await loaded([
    { ...(row(ENTRY_A, 'Qwen3-27B', SOURCE) as object), enabled: 'false' },
    { ...(row(ENTRY_B, 'Qwen3-27B_cp01', SOURCE) as object), enabled: null },
    row(ENTRY_C, 'Gemma3-4B', OTHER),
  ])
  const s = await section(main)
  for (const name of ['Qwen3-27B', 'Qwen3-27B_cp01']) {
    const tr = rowNamed(s, name)
    expect(switchOf(tr, name).checked, `${name} reads as on`).toBe(true)
    expect(
      within(tr).queryByText(en('instance-profile-model-enabled-off')),
      `${name} has no Off word`,
    ).toBeNull()
    expect(tr.getAttribute('data-enabled')).not.toBe('false')
  }
})

// ── 96.9: refusals ──────────────────────────────────────────────────────

/** The page on a row that answers `refusal` to its switch, toggled once. */
async function refused(refusal: () => Response) {
  const { main, bff } = await loaded(undefined, {
    instanceProfileEntryEnabled: () => refusal(),
  })
  const s = await section(main)
  const sw = switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B')
  sw.focus()
  fireEvent.click(sw)
  await quiet(bff)
  return { main, bff, s, sw }
}

test('96.9: a 401 puts the Switch back to its last read state, moves the focus to it and offers Sign in', async () => {
  const { main, sw } = await refused(() =>
    reply(401, { key: 'session-required', args: [] }),
  )
  expect(sw.checked, 'the last read state').toBe(true)
  expect(document.activeElement, 'the focus back on the Switch').toBe(sw)
  expect(
    within(main).getByRole('button', { name: en('session-sign-in') }),
    'the page keeps its Sign in button',
  ).toBeDefined()
})

test('96.9: a 403 shows the session-revoked text every write shows, and restores the Switch', async () => {
  const { main, sw } = await refused(() =>
    reply(403, { key: 'session-not-administrator', args: [] }),
  )
  expect(sw.checked, 'restored').toBe(true)
  const alert = within(main).getByRole('alert')
  expect(alert.textContent, 'the session-revoked text').toContain(
    en('session-revoked'),
  )
  expect(alert.textContent, 'not the raw refusal words').not.toContain(
    en('api-session-not-administrator'),
  )
})

test('96.9: a 404 no-instance-profile-model reads the page again and the row goes', async () => {
  let reads = 0
  const { main, bff } = await loaded(undefined, {
    instanceProfile: () => {
      reads += 1
      return reply(
        200,
        doc(reads === 1 ? BASE_ROWS : [BASE_ROWS[1], BASE_ROWS[2]]),
      )
    },
    instanceProfileEntryEnabled: () =>
      reply(404, { key: 'no-instance-profile-model', args: [] }),
  })
  const s = await section(main)
  fireEvent.click(switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B'))
  await quiet(bff)
  expect(reads, 'the page read again').toBeGreaterThanOrEqual(2)
  expect(
    bodyRows(s).map((r) => accName(r.querySelector('a')!)),
    'the gone row is out of the table',
  ).not.toContain('Qwen3-27B')
})

test('96.9: a 409 restores the Switch and shows its readable words, not the raw key', async () => {
  const { main, sw } = await refused(() =>
    reply(409, { key: 'instance-profile-model-several', args: [ENTRY_A] }),
  )
  expect(sw.checked, 'restored').toBe(true)
  const alert = within(main).getByRole('alert')
  expect(alert.textContent, 'the readable words of the key').toContain(
    en('api-instance-profile-model-several'),
  )
  expect(alert.textContent, 'no raw key shown').not.toContain(
    'instance-profile-model-several',
  )
})

test('96.9: a 500 with no JSON body restores the Switch and shows the request-failed words the other writes show', async () => {
  const { main, sw } = await refused(
    () => new Response('<html>oops</html>', { status: 500 }),
  )
  expect(sw.checked, 'restored').toBe(true)
  expect(
    within(main).getByRole('alert').textContent,
    'the request-failed words, not save-failed (a switch changes nothing else)',
  ).toContain(en('request-failed'))
})

test('96.9: a 503 with no key shows api-client-unavailable, as the other writes do', async () => {
  const { main, sw } = await refused(() => new Response('', { status: 503 }))
  expect(sw.checked, 'restored').toBe(true)
  expect(within(main).getByRole('alert').textContent).toContain(
    en('api-client-unavailable'),
  )
})

test('96.9: a re-read while the write is out keeps the fresh state when the write is refused', async () => {
  const pending = held()
  let reads = 0
  const { main, bff } = await loaded(undefined, {
    instanceProfile: () => {
      reads += 1
      // The second read is the page's own re-read (after the 404 of Gemma3-4B):
      // another administrator has switched Qwen3-27B off meanwhile.
      return reply(
        200,
        doc(
          reads === 1
            ? BASE_ROWS
            : [row(ENTRY_A, 'Qwen3-27B', SOURCE, false), BASE_ROWS[1]!],
        ),
      )
    },
    instanceProfileEntryEnabled: (_body, _p, entry, _n, init) =>
      entry === ENTRY_A
        ? pending.answer(init)
        : reply(404, { key: 'no-instance-profile-model', args: [] }),
  })
  const s = await section(main)
  fireEvent.click(switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B'))
  fireEvent.click(switchOf(rowNamed(s, 'Gemma3-4B'), 'Gemma3-4B'))
  await waitFor(() =>
    expect(reads, 'the page read again while A is out').toBeGreaterThanOrEqual(
      2,
    ),
  )
  pending.resolve(reply(500, { key: 'x', args: [] }))
  await quiet(bff)
  const fresh = await section(main)
  expect(
    switchOf(rowNamed(fresh, 'Qwen3-27B'), 'Qwen3-27B').checked,
    'the fresh read stays; the refusal does not restore the older state',
  ).toBe(false)
})

test('96.9: after a 404 the focus moves to the Models section heading or table, not the body', async () => {
  let reads = 0
  const { main, bff } = await loaded(undefined, {
    instanceProfile: () => {
      reads += 1
      return reply(
        200,
        doc(reads === 1 ? BASE_ROWS : [BASE_ROWS[1]!, BASE_ROWS[2]!]),
      )
    },
    instanceProfileEntryEnabled: () =>
      reply(404, { key: 'no-instance-profile-model', args: [] }),
  })
  const s = await section(main)
  fireEvent.click(switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B'))
  await quiet(bff)
  expect(document.activeElement, 'not lost to the body').not.toBe(document.body)
  expect(
    [s.querySelector('h2'), s.querySelector('table')],
    'the Models heading or the table holds the focus',
  ).toContain(document.activeElement)
})

test('96.9: a refused write is sent once: no retry, nothing written twice', async () => {
  const { bff } = await refused(() => reply(500, { key: 'x', args: [] }))
  expect(sentSwitches(bff), 'one PUT').toHaveLength(1)
})

test('96.9: a refusal puts back only the refused row; the other rows keep their state', async () => {
  const { main, s } = await refused(() => reply(500, { key: 'x', args: [] }))
  expect(
    switchOf(rowNamed(s, 'Qwen3-27B_cp01'), 'Qwen3-27B_cp01').checked,
    'an untouched row',
  ).toBe(true)
  expect(
    main.querySelectorAll('input[role="switch"]:not(:checked)'),
  ).toHaveLength(0)
})

// ── 96.12: all disabled ─────────────────────────────────────────────────

test('96.12: with every configuration disabled at arrival, the all-disabled line follows the table', async () => {
  const { main } = await loaded([
    row(ENTRY_A, 'Qwen3-27B', SOURCE, false),
    row(ENTRY_B, 'Qwen3-27B_cp01', SOURCE, false),
    row(ENTRY_C, 'Gemma3-4B', OTHER, false),
  ])
  const s = await section(main)
  const line = within(s).getByText(en('instance-profile-models-all-disabled'))
  expect(line.tagName, 'a paragraph').toBe('P')
  expect(
    line.closest('[role="alert"], [role="status"]'),
    'a standing fact, not an alert or a live region',
  ).toBeNull()
  expect(
    s.querySelector('table')!.compareDocumentPosition(line) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'after the table',
  ).not.toBe(0)
})

test('96.12: the all-disabled line is absent while one configuration is enabled', async () => {
  const { main } = await loaded([
    row(ENTRY_A, 'Qwen3-27B', SOURCE, false),
    row(ENTRY_B, 'Qwen3-27B_cp01', SOURCE, false),
    row(ENTRY_C, 'Gemma3-4B', OTHER),
  ])
  const s = await section(main)
  expect(
    within(s).queryByText(en('instance-profile-models-all-disabled')),
  ).toBeNull()
})

test('96.12: the all-disabled line goes at the first write that enables one', async () => {
  const { main, bff } = await loaded([
    row(ENTRY_A, 'Qwen3-27B', SOURCE, false),
    row(ENTRY_B, 'Qwen3-27B_cp01', SOURCE, false),
    row(ENTRY_C, 'Gemma3-4B', OTHER, false),
  ])
  const s = await section(main)
  expect(
    within(s).getByText(en('instance-profile-models-all-disabled')),
  ).toBeDefined()
  fireEvent.click(switchOf(rowNamed(s, 'Qwen3-27B'), 'Qwen3-27B'))
  await quiet(bff)
  expect(
    within(s).queryByText(en('instance-profile-models-all-disabled')),
  ).toBeNull()
})

// ── 96.13: what does not change ─────────────────────────────────────────

test('96.13: the profiles list counts a disabled configuration among the configurations', async () => {
  // A day-one guard: the list reads each profile's count, and the count holds
  // every entry, the disabled one among them. It stays green while the list
  // keeps counting the entries it is given.
  const bff = fakeBff({
    instanceProfiles: [
      {
        id: PROFILE,
        server: 'default',
        models: [SOURCE, OTHER],
        shadowCount: 3,
        usedBy: [],
      },
    ],
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
  })
  startAt('#/profiles/instance')
  render(<App />)
  const main = screen.getByRole('main')
  // The count sits in the cell and, below 640 px, in the folded line too.
  const counts = await within(main).findAllByText(
    en('instance-profiles-configurations-count', '3'),
  )
  expect(counts.length, 'the count of three is shown').toBeGreaterThan(0)
  await quiet(bff)
})
