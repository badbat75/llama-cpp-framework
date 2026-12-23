// Brief 98d (S7wd, fe/briefs/98d-strata-configuration.md) criteria 98d.4 to
// 98d.6 and 98d.8: the one-model rule on the instance profile page of a Strata
// profile (the Configurations table at #/profiles/instance/<p>). The entry page
// of one configuration is in StrataEntry98d.test.tsx. Criterion 98d.8's 320 px,
// 200 % and dark parts are the UX check's (fe/ux/check.js STRATA_STATES). A
// llama.cpp profile keeps its table (the guard at the end). Names: `98 98d.n:`.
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
import { instanceProfileHref } from './route.ts'
import {
  accName,
  before,
  deferred,
  en,
  fakeBff,
  quiet,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'strata-ip'
const SERVER = 'strata-edge'
const ORIGINAL = 'strata-a'
/** Two configurations of the profile, the first on in the tests that say so. */
const A = 'a1b2c3d4'
const B = 'b2c3d4e5'
/** The configuration an add creates in the add tests. */
const NEW = 'c3d4e5f6'
const NAME_A = 'Qwen-fast'
const NAME_B = 'Qwen-slow'
const NAME_NEW = 'Qwen-new'
const PROFILE_PATH = `/api/profiles/instance/${PROFILE}`
const SERVERS: ServerProfile[] = [
  { id: SERVER, engine: 'strata', engineAvailable: true, tags: [], port: 8081 },
]
const POOL: InstanceProfile[] = [
  {
    id: PROFILE,
    engine: 'strata',
    engineAvailable: true,
    server: SERVER,
    models: [ORIGINAL],
    usedBy: [],
  },
]
const MODEL_POOL: ModelProfile[] = [
  {
    id: ORIGINAL,
    engine: 'strata',
    engineAvailable: true,
    usedBy: [PROFILE],
    model: '',
  },
]
const NAMES: ProfileNamesBody = {
  server: { [SERVER]: 'Edge' },
  instance: { [PROFILE]: 'Strata' },
  model: { [ORIGINAL]: 'strata-a' },
}

/** A configuration as the record lists it: its name, its switch's state. */
type Row = {
  id: string
  name: string
  shadowOf: { id: string; name: string | null }
  keys: number
  enabled: boolean
}

function row(id: string, name: string, enabled: boolean): Row {
  return {
    id,
    name,
    shadowOf: { id: ORIGINAL, name: NAMES.model[ORIGINAL] ?? null },
    keys: 0,
    enabled,
  }
}

function doc(rows: Row[]): Record<string, unknown> {
  return {
    id: PROFILE,
    server: SERVER,
    models: rows,
    usedBy: [],
    revision: 'r1',
  }
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt(instanceProfileHref(PROFILE))
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The page on PROFILE, quiet. `rows` is read at each GET, so an add that
 * pushes a row shows it at the re-read. */
async function loaded(rows: Row[], options: BffOptions = {}) {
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

/** The body row whose configuration link reads `name`. */
function rowNamed(s: HTMLElement, name: string): HTMLTableRowElement {
  const table = s.querySelector('table')!
  const tr = [...table.tBodies[0]!.rows].find(
    (r) =>
      r.querySelector('a') !== null && accName(r.querySelector('a')!) === name,
  )
  expect(tr, `a row named ${name}`).toBeDefined()
  return tr!
}

/** The Switch of the row named `name`: "Serve {name}" (brief 96). */
function switchFor(s: HTMLElement, name: string): HTMLInputElement {
  return within(rowNamed(s, name)).getByRole('switch', {
    name: en('instance-profile-model-enabled-switch', name),
  }) as HTMLInputElement
}

/** The PUTs the page sent to a configuration's switch, in order. */
function sentSwitch(bff: ReturnType<typeof fakeBff>, id: string) {
  return bff.to('PUT', `${PROFILE_PATH}/models/${id}/enabled`)
}

/** The reads the page made of the profile. */
function reads(bff: ReturnType<typeof fakeBff>) {
  return bff.to('GET', PROFILE_PATH)
}

/** The text of the tip a disabled switch is described by. */
function tipOf(sw: HTMLElement): string {
  return (sw.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
}

/** Opens the add form, picks the model, and presses Add. */
async function addModel(s: HTMLElement): Promise<HTMLElement> {
  fireEvent.click(
    within(s).getByRole('button', { name: en('instance-profile-models-add') }),
  )
  const form = await within(s).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  const select = within(form).getByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  }) as HTMLSelectElement
  const option = [...select.options].find((o) => o.textContent === 'strata-a')
  expect(option, 'the Strata model profile is listed').toBeDefined()
  fireEvent.change(select, { target: { value: option!.value } })
  fireEvent.click(
    within(form).getByRole('button', {
      name: en('instance-profile-models-add-button'),
    }),
  )
  return form
}

// ── 98d.4: the one-model rule ───────────────────────────────────────────

test('98 98d.4: the one-model paragraph is drawn once under the Configurations heading, as a muted paragraph, not a notice', async () => {
  const { main } = await loaded([row(A, NAME_A, false), row(B, NAME_B, false)])
  const s = await section(main)
  const heading = within(s).getByRole('heading', {
    name: en('instance-profile-models-title'),
  })
  const texts = within(s).queryAllByText(
    en('instance-profile-strata-one-model'),
  )
  expect(texts, 'the paragraph, once').toHaveLength(1)
  const p = texts[0]!
  expect(p.tagName, 'a paragraph').toBe('P')
  expect(p.classList.contains('muted'), 'muted').toBe(true)
  expect(p.closest('[role="alert"]'), 'not an alert').toBeNull()
  expect(before(heading, p), 'after the heading').toBe(true)
})

test('98 98d.4: with one configuration on, every other switch is disabled and the one on stays enabled', async () => {
  const { main } = await loaded([row(A, NAME_A, true), row(B, NAME_B, false)])
  const s = await section(main)
  expect(switchFor(s, NAME_B).getAttribute('aria-disabled'), 'B').toBe('true')
  expect(switchFor(s, NAME_A).getAttribute('aria-disabled'), 'A').toBeNull()
  expect(switchFor(s, NAME_A).disabled, 'A is not disabled').toBe(false)
})

test('98 98d.4: a disabled switch is reachable (not natively disabled) and its tip names the configuration on, as its description', async () => {
  const { main } = await loaded([row(A, NAME_A, true), row(B, NAME_B, false)])
  const s = await section(main)
  const b = switchFor(s, NAME_B)
  expect(b.disabled, 'focusable, so the tip is reachable').toBe(false)
  expect(tipOf(b), 'the tip is the description').toBe(
    en('strata-one-model-tip', NAME_A),
  )
})

test('98 98d.4: switching the configuration on off enables the others at once, with no reload', async () => {
  const { bff, main } = await loaded([
    row(A, NAME_A, true),
    row(B, NAME_B, false),
  ])
  const s = await section(main)
  expect(
    switchFor(s, NAME_B).getAttribute('aria-disabled'),
    'precondition: B is held by the rule',
  ).toBe('true')
  const readsBefore = reads(bff).length
  fireEvent.click(switchFor(s, NAME_A))
  await waitFor(() =>
    expect(switchFor(s, NAME_B).getAttribute('aria-disabled')).toBeNull(),
  )
  expect(sentSwitch(bff, A), 'one switch write').toHaveLength(1)
  expect(sentSwitch(bff, A)[0]!.body).toEqual({ enabled: false })
  expect(reads(bff), 'no reload of the profile').toHaveLength(readsBefore)
})

test('98 98d.4: with no configuration on, every switch is enabled', async () => {
  const { main } = await loaded([row(A, NAME_A, false), row(B, NAME_B, false)])
  const s = await section(main)
  for (const name of [NAME_A, NAME_B])
    expect(switchFor(s, name).getAttribute('aria-disabled'), name).toBeNull()
})

test('98 98d.4: switching one on disables the others only once its write answers', async () => {
  const pending = deferred()
  const { bff, main } = await loaded(
    [row(A, NAME_A, false), row(B, NAME_B, false)],
    { instanceProfileEntryEnabled: () => pending.promise },
  )
  const s = await section(main)
  fireEvent.click(switchFor(s, NAME_B))
  await waitFor(() => expect(sentSwitch(bff, B)).toHaveLength(1))
  expect(
    switchFor(s, NAME_A).getAttribute('aria-disabled'),
    'no optimistic disable while the write is out',
  ).toBeNull()
  pending.resolve(reply(200, { running: [], notConverged: [] }))
  await waitFor(() =>
    expect(switchFor(s, NAME_A).getAttribute('aria-disabled')).toBe('true'),
  )
})

test('98 98d.4 (guard): a llama.cpp profile with two on draws no one-model paragraph and no disabled switch', async () => {
  const { main } = await loaded([row(A, NAME_A, true), row(B, NAME_B, true)], {
    instanceProfiles: [
      { id: PROFILE, server: 'default', models: [ORIGINAL], usedBy: [] },
    ],
    serverProfiles: [{ id: 'default', tags: [], port: 8080 }],
    modelProfiles: [
      {
        id: ORIGINAL,
        engine: 'llama.cpp',
        engineAvailable: true,
        usedBy: [PROFILE],
        model: '/m/strata-a.gguf',
      },
    ],
  })
  const s = await section(main)
  expect(
    within(s).queryAllByText(en('instance-profile-strata-one-model')),
  ).toHaveLength(0)
  expect(switchFor(s, NAME_A).getAttribute('aria-disabled')).toBeNull()
  expect(switchFor(s, NAME_B).getAttribute('aria-disabled')).toBeNull()
})

// ── 98d.5: add a configuration, Strata ──────────────────────────────────

test('98 98d.5: a configuration added while one is on is listed switched off, and the status names both, once', async () => {
  const rows = [row(A, NAME_A, true)]
  const { main } = await loaded(rows, {
    instanceProfileModelAdd: () => {
      rows.push(row(NEW, NAME_NEW, false))
      return reply(201, {
        id: NEW,
        name: NAME_NEW,
        enabled: false,
        running: [],
        notConverged: [],
      })
    },
  })
  const s = await section(main)
  await addModel(s)
  const text = en('instance-profile-strata-added-off', NAME_NEW, NAME_A)
  const status = await within(main).findByText(text)
  expect(
    status.closest('[role="status"]'),
    'a status, not an alert',
  ).not.toBeNull()
  expect(status.closest('[role="alert"]')).toBeNull()
  expect(within(main).getAllByText(text), 'announced once').toHaveLength(1)
  const sw = switchFor(s, NAME_NEW)
  expect(sw.checked, 'the new one is off').toBe(false)
  expect(sw.getAttribute('aria-disabled'), 'and held by the rule').toBe('true')
})

test('98 98d.5: a configuration added while none is on is switched on, and the existing added text shows', async () => {
  const rows = [row(A, NAME_A, false)]
  const { main } = await loaded(rows, {
    instanceProfileModelAdd: () => {
      rows.push(row(NEW, NAME_NEW, true))
      return reply(201, {
        id: NEW,
        name: NAME_NEW,
        enabled: true,
        running: [],
        notConverged: [],
      })
    },
  })
  const s = await section(main)
  const form = await addModel(s)
  const name = (within(form).getByRole('textbox') as HTMLInputElement).value
  await within(main).findByText(en('instance-profile-model-added', name))
  expect(switchFor(s, NAME_NEW).checked, 'switched on').toBe(true)
  expect(
    within(main).queryAllByText(
      en('instance-profile-strata-added-off', NAME_NEW, NAME_A),
    ),
    'no switched-off text',
  ).toHaveLength(0)
})

// ── 98d.6: the refusal as a backstop ────────────────────────────────────

test('98 98d.6: a 409 strata-one-model on a switch shows its text in the table alert, re-reads, and puts the switches back as read', async () => {
  const { bff, main } = await loaded(
    [row(A, NAME_A, false), row(B, NAME_B, false)],
    {
      instanceProfileEntryEnabled: () =>
        reply(409, { key: 'strata-one-model', args: [] }),
    },
  )
  const s = await section(main)
  const readsBefore = reads(bff).length
  fireEvent.click(switchFor(s, NAME_A))
  const alert = await within(s).findByText(en('api-strata-one-model'))
  expect(alert.closest('[role="alert"]'), 'in the table alert').not.toBeNull()
  await waitFor(() => expect(reads(bff).length).toBeGreaterThan(readsBefore))
  expect(switchFor(s, NAME_A).checked, 'read again: still off').toBe(false)
  expect(switchFor(s, NAME_B).checked, 'read again: still off').toBe(false)
})

test('98 98d.6: a profile read with two on shows the refusal text once above the table, with every on-switch enabled', async () => {
  const { main } = await loaded([row(A, NAME_A, true), row(B, NAME_B, true)])
  const s = await section(main)
  const table = s.querySelector('table')!
  const notices = within(main).queryAllByText(en('api-strata-one-model'))
  expect(notices, 'the Notice, once').toHaveLength(1)
  expect(
    notices[0]!.classList.contains('muted'),
    'not the muted paragraph',
  ).toBe(false)
  expect(before(notices[0]!, table), 'above the table').toBe(true)
  expect(switchFor(s, NAME_A).getAttribute('aria-disabled')).toBeNull()
  expect(switchFor(s, NAME_B).getAttribute('aria-disabled')).toBeNull()
  expect(
    within(s).queryAllByText(en('instance-profile-strata-one-model')),
    'the paragraph is still drawn once',
  ).toHaveLength(1)
})

/** The tip texts of the page that are drawn and not hidden (a closed tip is
 * not drawn; the reader's copy of it is hidden). */
function shownTips(text: string): HTMLElement[] {
  return screen
    .queryAllByText(text)
    .filter((el) => el.closest('[hidden]') === null)
}

test('98 98d.4: a tap on a held switch shows its tip, and the tap writes nothing', async () => {
  const { bff, main } = await loaded([
    row(A, NAME_A, true),
    row(B, NAME_B, false),
  ])
  const s = await section(main)
  const tip = en('strata-one-model-tip', NAME_A)
  expect(shownTips(tip), 'closed at first').toHaveLength(0)
  fireEvent.click(switchFor(s, NAME_B))
  await waitFor(() =>
    expect(shownTips(tip), 'the tap shows the tip').toHaveLength(1),
  )
  expect(sentSwitch(bff, B), 'the tap writes nothing').toHaveLength(0)
})

test('98 98d.4: a held switch that is focused shows its tip, and Escape dismisses it', async () => {
  const { main } = await loaded([row(A, NAME_A, true), row(B, NAME_B, false)])
  const s = await section(main)
  const tip = en('strata-one-model-tip', NAME_A)
  const b = switchFor(s, NAME_B)
  b.focus()
  await waitFor(() =>
    expect(shownTips(tip), 'focus shows the tip').toHaveLength(1),
  )
  fireEvent.keyDown(b, { key: 'Escape' })
  await waitFor(() =>
    expect(shownTips(tip), 'Escape dismisses it').toHaveLength(0),
  )
  expect(document.activeElement, 'the focus stays on the switch').toBe(b)
})

test('98 98d.4: a switch focused while free keeps the focus when another turns on and it becomes held', async () => {
  const { main } = await loaded([row(A, NAME_A, false), row(B, NAME_B, false)])
  const s = await section(main)
  const b = switchFor(s, NAME_B)
  b.focus()
  fireEvent.click(switchFor(s, NAME_A))
  await waitFor(() =>
    expect(b.getAttribute('aria-disabled'), 'B is held now').toBe('true'),
  )
  expect(document.activeElement, 'the focus stays on B').toBe(b)
})

test('98 98d.6: the two-on Notice counts only the switches whose write answered, not one still in flight', async () => {
  const onA = deferred()
  const onB = deferred()
  const { main } = await loaded(
    [row(A, NAME_A, false), row(B, NAME_B, false)],
    {
      instanceProfileEntryEnabled: (_body, _profile, entry) =>
        entry === A ? onA.promise : onB.promise,
    },
  )
  const s = await section(main)
  fireEvent.click(switchFor(s, NAME_A))
  fireEvent.click(switchFor(s, NAME_B))
  expect(
    within(main).queryAllByText(en('api-strata-one-model')),
    'no Notice while both writes are in flight',
  ).toHaveLength(0)
  onA.resolve(reply(200, { running: [], notConverged: [] }))
  await waitFor(() =>
    expect(switchFor(s, NAME_A).checked, 'A answered on').toBe(true),
  )
  expect(
    within(main).queryAllByText(en('api-strata-one-model')),
    'no Notice while B is still in flight',
  ).toHaveLength(0)
  onB.resolve(reply(200, { running: [], notConverged: [] }))
  await waitFor(() =>
    expect(
      within(main).queryAllByText(en('api-strata-one-model')),
      'the Notice once both answered on',
    ).toHaveLength(1),
  )
})

// PLAN.md 13c: switching on a configuration with no prefill chunk under a model
// profile that sets speculative decoding is refused by the manager.
test('13c SP: a strata-spec-needs-prefill on a switch shows its text in the table alert and the switch stays off', async () => {
  const { main } = await loaded([row(A, NAME_A, false)], {
    instanceProfileEntryEnabled: () =>
      reply(422, { key: 'strata-spec-needs-prefill', args: [] }),
  })
  const s = await section(main)
  fireEvent.click(switchFor(s, NAME_A))
  const alert = await within(s).findByText(en('api-strata-spec-needs-prefill'))
  expect(alert.closest('[role="alert"]'), 'in the table alert').not.toBeNull()
  expect(switchFor(s, NAME_A).checked, 'still off').toBe(false)
})
