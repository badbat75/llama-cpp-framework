// Brief 81 (slice S17e, fe/briefs/81-model-entry-start-from.md): the add model
// form's "Start from" choice and its source picker. One test per criterion,
// 81.1 to 81.12; the test name cites the criterion. The fixture is the office
// profile page with a copy-source pool of four rows (two named profiles whose
// pairs are offered, one unnamed profile and one unnamed model whose pairs are
// dropped) and an explicit names store, so every option text is a name.
//
// What jsdom cannot see is left to the designer's `fe/ux` run: the responsive
// geometry of 81.11 and the arrow-key radio movement of 81.10 (native browser
// behaviour), pinned in the `instance-profile-add-copy` state of fe/ux/check.js.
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
import { instanceProfileHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  before,
  deferred,
  en,
  fakeBff,
  isHidden,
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

/** The profile every test opens, and its routes (IP4's paths). */
const PROFILE = 'office'
const READ = `/api/profiles/instance/${PROFILE}`
const MODELS_POST = `${READ}/models`
/** The copy-source read: the pool, issued at each opening of the form (81.2). */
const POOL_READ = '/api/profiles/instance'
/** The pair separator: U+00B7 with a space on each side (81.3). */
const SEP = ' \u00B7 '

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

/** The names store: p1 is named A by the store, m1..m3 by it; m9 is not. */
const NAMES: ProfileNamesBody = {
  server: {},
  instance: { p1: 'A' },
  model: { m1: 'M1', m2: 'M2', m3: 'M3' },
}

/** The copy-source pool. p1 has no row name (the store names it A); p2 is named
 *  B by its row; p3 is named by neither (its pair is dropped); p4 is named D but
 *  lists m9, which the store does not name (its pair is dropped). */
const POOL: InstanceProfile[] = [
  { id: 'p1', server: 'default', models: ['m1', 'm2'], usedBy: [] },
  { id: 'p2', name: 'B', server: 'default', models: ['m3'], usedBy: [] },
  { id: 'p3', name: null, server: 'default', models: ['m1'], usedBy: [] },
  { id: 'p4', name: 'D', server: 'default', models: ['m9'], usedBy: [] },
]

/** The model pool the add lists: office lists m3, so m1 and m2 are left. */
const MODEL_POOL: ModelProfile[] = [
  {
    id: 'm1',
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: '/m/m1.gguf',
  },
  {
    id: 'm2',
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: '/m/m2.gguf',
  },
  {
    id: 'm3',
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [PROFILE],
    model: '/m/m3.gguf',
  },
]

/** The page's read: the contract's body, over `over`. */
function doc(over: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [{ id: 'm3', keys: 0 }],
    usedBy: [],
    revision: 'r1',
    ...over,
  }
}

/** The reads answer these rows in order, the last one for ever after. */
function readsInOrder(rows: Record<string, unknown>[]) {
  let n = 0
  return () => reply(200, rows[Math.min(n++, rows.length - 1)] ?? doc())
}

/** The pair name a select option shows: `<profile> · <model>`. */
const pairText = (profile: string, model: string) => `${profile}${SEP}${model}`

beforeEach(() => startAt(instanceProfileHref(PROFILE)))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

function flushTasks(n = 2) {
  return act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function choose(select: HTMLElement, value: string) {
  fireEvent.change(select, { target: { value } })
}

/** The app on the profile's page, quiet. */
async function loaded(options: BffOptions = {}) {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, doc()),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await waitFor(() =>
    expect(document.title, 'the title names the profile').toBe(
      en('page-title', PROFILE),
    ),
  )
  await quiet(bff)
  return { bff, main }
}

/** The Model profiles section. */
async function modelsSection(main: HTMLElement): Promise<HTMLElement> {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-models-title'),
  })
  const s = h2.closest('section') ?? h2.parentElement
  expect(s, 'the section holds its heading').not.toBeNull()
  return s as HTMLElement
}

/** Press the `+` and return the form it opened, in place. */
async function openAdd(s: HTMLElement): Promise<HTMLElement> {
  press(
    within(s).getByRole('button', { name: en('instance-profile-models-add') }),
  )
  return within(s).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
}

function modelSelect(form: HTMLElement): HTMLSelectElement {
  return within(form).getByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  }) as HTMLSelectElement
}

function addVerb(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', {
    name: en('instance-profile-models-add-button'),
  })
}

function cancelVerb(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', { name: en('confirm-cancel') })
}

function fieldset(form: HTMLElement): HTMLElement {
  return within(form).getByRole('group', {
    name: en('model-profile-start-from'),
  })
}

function radio(form: HTMLElement, key: string): HTMLInputElement {
  return within(form).getByRole('radio', { name: en(key) }) as HTMLInputElement
}

/** The copy select, found by its visible label; it is returned even while the
 *  CopyField is mounted behind `hidden`, which the role tree skips. */
function copySelectIn(form: HTMLElement): HTMLSelectElement | null {
  for (const label of form.querySelectorAll('label')) {
    if (
      (label.textContent ?? '').trim() !==
      en('instance-profile-models-copy-from')
    )
      continue
    const id = label.getAttribute('for')
    if (!id) continue
    for (const sel of form.querySelectorAll('select')) {
      if (sel.id === id) return sel as HTMLSelectElement
    }
  }
  return null
}

/** The visible copy select (the copy radio checked). */
function copySelect(form: HTMLElement): HTMLSelectElement {
  const sel = within(form).queryByRole('combobox', {
    name: en('instance-profile-models-copy-from'),
  }) as HTMLSelectElement | null
  expect(sel, 'the copy select is shown').not.toBeNull()
  return sel!
}

function saveActions(form: HTMLElement): HTMLElement {
  const row = form.querySelector('.save-actions')
  expect(row, 'the form ends with a .save-actions row').not.toBeNull()
  return row as HTMLElement
}

/** Choose an option by its text, however the value is encoded. */
function pickOption(select: HTMLSelectElement, text: string) {
  const option = [...select.options].find(
    (o) => (o.textContent ?? '').trim() === text,
  )
  expect(option, `the option ${text}`).toBeTruthy()
  choose(select, option!.value)
}

/** What `el` says about itself at the moment the focus lands on it. */
function watchFocus(el: HTMLElement, form: HTMLElement, wanted: string) {
  const at = { focused: false, described: [] as string[], shown: false }
  el.addEventListener('focus', () => {
    at.focused = true
    at.described = (el.getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .filter(Boolean)
      .map((id) => document.getElementById(id)?.textContent ?? `(no #${id})`)
    at.shown = (form.textContent ?? '').includes(wanted)
  })
  return at
}

function sentAdd(bff: ReturnType<typeof fakeBff>): unknown[] {
  return bff.calls
    .filter((c) => c.method === 'POST' && c.path === MODELS_POST)
    .map((c) => c.body)
}

function poolReads(bff: ReturnType<typeof fakeBff>): number {
  return bff.to('GET', POOL_READ).length
}

// ── 81.1: the fieldset ──────────────────────────────────────────────────

test('81.1: after the + the form holds the Model profile field, the Start from fieldset, the CopyField and one .save-actions row with a primary Add and a Cancel, the two native radios named by their labels with the defaults checked, and the copy radio only with a named pair', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  const set = fieldset(form)
  expect(set.tagName, 'a fieldset').toBe('FIELDSET')
  const model = modelSelect(form)
  const copyField = copySelectIn(form)?.closest('.field')
  const actions = saveActions(form)
  expect(
    before(model, set),
    'the fieldset is after the Model profile field',
  ).toBe(true)
  expect(before(set, copyField!), 'the CopyField is after the fieldset').toBe(
    true,
  )
  expect(before(copyField!, actions), 'the .save-actions row is last').toBe(
    true,
  )
  const add = within(actions).getByRole('button', {
    name: en('instance-profile-models-add-button'),
  })
  const cancel = within(actions).getByRole('button', {
    name: en('confirm-cancel'),
  })
  expect(add.className.split(/\s+/), 'Add is the primary verb').toContain(
    'primary',
  )
  expect(cancel.className.split(/\s+/), 'Cancel is secondary').toContain(
    'secondary',
  )
  const radios = within(set).getAllByRole('radio') as HTMLInputElement[]
  expect(
    radios.map((r) => r.getAttribute('type')),
    'native radios',
  ).toEqual(['radio', 'radio'])
  expect(
    radios.map(
      (r) => radio(form, 'instance-profile-models-source-defaults') === r,
    ),
    'the first is the defaults radio',
  ).toEqual([true, false])
  expect(
    radios.map((r) => r.checked),
    'the defaults radio is checked on open',
  ).toEqual([true, false])
  // The copy radio is in the DOM only with a named pair: an empty pool leaves
  // no fieldset at all, so the form is exactly what it is today.
  cleanup()
  const empty = await loaded({ instanceProfiles: [] })
  const emptyForm = await openAdd(await modelsSection(empty.main))
  await quiet(empty.bff)
  expect(
    within(emptyForm).queryByRole('group', {
      name: en('model-profile-start-from'),
    }),
    'no named pair: no fieldset, the form as today',
  ).toBeNull()
  expect(
    within(emptyForm).queryAllByRole('radio'),
    'no named pair: no radio',
  ).toHaveLength(0)
})

// ── 81.2: the read ──────────────────────────────────────────────────────

test('81.2: opening the form sends one GET /api/profiles/instance, closing sends none more, and reopening sends one again', async () => {
  const { bff, main } = await loaded()
  const s = await modelsSection(main)
  expect(poolReads(bff), 'the page itself reads no pool').toBe(0)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  await quiet(bff)
  expect(poolReads(bff), 'one read at the opening').toBe(1)
  press(cancelVerb(form))
  await flushTasks()
  await quiet(bff)
  expect(poolReads(bff), 'closing sends none more').toBe(1)
  await openAdd(s)
  await quiet(bff)
  expect(poolReads(bff), 'reopening reads again').toBe(2)
})

test('81.2: while the read is pending the form is exactly as today, and the radio appears once it answers, without a failure line anywhere', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({
    instanceProfiles: () => gate.promise,
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await waitFor(() => expect(poolReads(bff)).toBe(1))
  expect(
    within(form).queryByRole('group', { name: en('model-profile-start-from') }),
    'pending: no fieldset',
  ).toBeNull()
  expect(
    within(form).queryAllByRole('radio'),
    'pending: no radio',
  ).toHaveLength(0)
  expect(copySelectIn(form), 'pending: no CopyField').toBeNull()
  expect(
    within(form).queryAllByRole('alert'),
    'pending: no failure line',
  ).toHaveLength(0)
  gate.resolve(reply(200, { rows: POOL }))
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  expect(
    within(form).queryAllByRole('alert'),
    'the answered read leaves no failure line',
  ).toHaveLength(0)
})

test('81.2: a failed read, a malformed body, a 401 and a 403 each leave the form as today with no failure text, and the plain add is unaffected', async () => {
  const cases: [string, BffOptions][] = [
    ['a failed read', { instanceProfiles: () => reply(503, {}) }],
    ['a malformed body', { instanceProfiles: () => reply(200, { rows: 42 }) }],
    [
      'a 401',
      {
        instanceProfiles: () =>
          reply(401, { key: 'session-required', args: [] }),
      },
    ],
    [
      'a 403',
      {
        instanceProfiles: () =>
          reply(403, { key: 'session-not-administrator', args: [] }),
      },
    ],
  ]
  for (const [label, options] of cases) {
    const { bff, main } = await loaded(options)
    const s = await modelsSection(main)
    const form = await openAdd(s)
    await quiet(bff)
    expect(
      within(form).queryByRole('group', {
        name: en('model-profile-start-from'),
      }),
      `${label}: no fieldset`,
    ).toBeNull()
    expect(copySelectIn(form), `${label}: no CopyField`).toBeNull()
    expect(
      within(form).queryAllByRole('alert'),
      `${label}: no failure line`,
    ).toHaveLength(0)
    // The plain add is unaffected: the form is exactly as today and works, so a
    // plain add still posts {model} (a source-read 401 signs nobody out).
    choose(modelSelect(form), 'm1')
    press(addVerb(form))
    await waitFor(() => expect(sentAdd(bff)).toHaveLength(1))
    expect(
      sentAdd(bff)[0],
      `${label}: the plain add still posts {model}`,
    ).toEqual({ model: 'm1' })
    cleanup()
  }
})

test('81.2: after a 201 with the form closed no pool read is sent until the next opening', async () => {
  const { bff, main } = await loaded({
    instanceProfile: readsInOrder([
      doc({ models: [{ id: 'm3', keys: 0 }] }),
      doc({
        models: [
          { id: 'm3', keys: 0 },
          { id: 'm1', keys: 0 },
        ],
      }),
    ]),
    instanceProfileModelAdd: () =>
      reply(201, { running: [], notConverged: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(form), 'm1')
  press(addVerb(form))
  await waitFor(() => expect(sentAdd(bff)).toHaveLength(1))
  await flushTasks(8)
  await quiet(bff)
  expect(poolReads(bff), 'the opening read stands, the 201 adds none').toBe(1)
  await openAdd(s)
  await quiet(bff)
  expect(poolReads(bff), 'the next opening reads again').toBe(2)
})

// ── 81.3: the list and the select ───────────────────────────────────────

test('81.3: the copy select offers the named pairs in the pool and file order as names, the choose option first with an empty value, drops a pair missing either name, and is the CopyField with its label and About hint', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  press(radio(form, 'instance-profile-models-source-copy'))
  const pick = copySelect(form)
  expect(
    [...pick.options].map((o) => (o.textContent ?? '').trim()),
    'the choose option, then the named pairs in order',
  ).toEqual([
    en('instance-profile-models-copy-choose'),
    pairText('A', 'M1'),
    pairText('A', 'M2'),
    pairText('B', 'M3'),
  ])
  expect(pick.options[0]!.value, 'the choose option has no value').toBe('')
  const texts = [...pick.options].map((o) => o.textContent ?? '')
  expect(
    texts.some((t) => t.includes('p3') || t.includes('m9') || t.includes('D')),
    'a pair missing a name is not offered, and no id is shown',
  ).toBe(false)
  // The label and the About hint.
  const label = [...form.querySelectorAll('label')].find(
    (l) =>
      (l.textContent ?? '').trim() === en('instance-profile-models-copy-from'),
  )
  expect(label, 'the label is Model entry to copy').toBeTruthy()
  expect(label!.getAttribute('for'), 'the label names the select').toBe(pick.id)
  const described = (pick.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? '')
  expect(
    described.some((d) => d.includes(en('instance-profile-models-copy-hint'))),
    'the hint describes the select',
  ).toBe(true)
})

// ── 81.4: switching ─────────────────────────────────────────────────────

test('81.4: checking copy and picking a pair then checking the defaults keeps the pair, moves no focus and sends nothing, and the CopyField stays mounted behind hidden', async () => {
  const { bff, main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  const copy = radio(form, 'instance-profile-models-source-copy')
  const defaults = radio(form, 'instance-profile-models-source-defaults')
  press(copy)
  const pick = copySelect(form)
  pickOption(pick, pairText('A', 'M1'))
  const kept = pick.value
  press(defaults)
  expect(document.activeElement, 'the switch to defaults moves no focus').toBe(
    defaults,
  )
  const hidden = copySelectIn(form)
  expect(hidden, 'the CopyField stays mounted behind hidden').not.toBeNull()
  expect(isHidden(hidden), 'and it is hidden').toBe(true)
  expect(hidden!.value, 'the pair is kept').toBe(kept)
  await quiet(bff)
  expect(sentAdd(bff), 'switching sends nothing').toEqual([])
  press(copy)
  expect(document.activeElement, 'the switch to copy moves no focus').toBe(copy)
  expect(copySelect(form).value, 'checking copy again shows the pair').toBe(
    kept,
  )
})

test('81.4, 81.5 (S17e review D1): after checking copy, picking a pair and switching back to the defaults, Add posts {model} alone and the status is instance-profile-model-added, never the copied line', async () => {
  const { bff, main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(201, { running: [], notConverged: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  press(radio(form, 'instance-profile-models-source-copy'))
  pickOption(copySelect(form), pairText('A', 'M1'))
  press(radio(form, 'instance-profile-models-source-defaults'))
  choose(modelSelect(form), 'm1')
  press(addVerb(form))
  await waitFor(() => expect(sentAdd(bff)).toHaveLength(1))
  expect(
    sentAdd(bff)[0],
    'the kept pair posts nothing: the body is the model alone',
  ).toEqual({ model: 'm1' })
  await flushTasks(8)
  const status = within(s).getByText(en('instance-profile-model-added', 'M1'))
  expect(
    status.closest('[role="status"]'),
    'the status is the added line',
  ).not.toBeNull()
  expect(
    within(s).queryByText(
      en('instance-profile-model-added-copied', 'M1', pairText('A', 'M1')),
    ),
    'the copied line is never shown',
  ).toBeNull()
})

// ── 81.5: the checks and the bodies ─────────────────────────────────────

test('81.5: Add with no model chosen says field-error-choose under the model select and sends nothing; with the copy radio on the choose option the same check lands under the copy select, and with no model either the model check wins', async () => {
  const { bff, main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  // No model, defaults: the model check.
  const model = modelSelect(form)
  const modelAt = watchFocus(model, form, en('field-error-choose'))
  press(addVerb(form))
  await flushTasks()
  expect(model.getAttribute('aria-invalid'), 'the model select is marked').toBe(
    'true',
  )
  expect(modelAt.focused, 'the focus is on the model select').toBe(true)
  await quiet(bff)
  expect(sentAdd(bff), 'nothing sent').toEqual([])
  // Copy radio on the choose option, a model chosen: the copy check.
  cleanup()
  const second = await loaded()
  const form2 = await openAdd(await modelsSection(second.main))
  await within(form2).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  press(radio(form2, 'instance-profile-models-source-copy'))
  choose(modelSelect(form2), 'm1')
  const pick = copySelect(form2)
  const pickAt = watchFocus(pick, form2, en('field-error-choose'))
  press(addVerb(form2))
  await flushTasks()
  expect(pick.getAttribute('aria-invalid'), 'the copy select is marked').toBe(
    'true',
  )
  expect(
    (pick.getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .some((id) =>
        (document.getElementById(id)?.textContent ?? '').includes(
          en('field-error-choose'),
        ),
      ),
    'the copy select is described by the words',
  ).toBe(true)
  expect(pickAt.focused, 'the focus is on the copy select').toBe(true)
  await quiet(second.bff)
  expect(sentAdd(second.bff), 'nothing sent').toEqual([])
  // Copy radio checked and no model chosen: the model check wins (DOM order).
  cleanup()
  const third = await loaded()
  const form3 = await openAdd(await modelsSection(third.main))
  await within(form3).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  press(radio(form3, 'instance-profile-models-source-copy'))
  press(addVerb(form3))
  await flushTasks()
  expect(
    modelSelect(form3).getAttribute('aria-invalid'),
    'the model check wins: the model select is marked',
  ).toBe('true')
  expect(
    copySelectIn(form3)?.getAttribute('aria-invalid'),
    'the copy select is not marked',
  ).not.toBe('true')
})

test('81.5: a plain add posts {model} and a copy posts {model, fromProfile, fromModel} with the selected pair ids and nothing else', async () => {
  const plain = await loaded({
    instanceProfile: readsInOrder([
      doc({ models: [{ id: 'm3', keys: 0 }] }),
      doc({
        models: [
          { id: 'm3', keys: 0 },
          { id: 'm1', keys: 0 },
        ],
      }),
    ]),
    instanceProfileModelAdd: () =>
      reply(201, { running: [], notConverged: [] }),
  })
  const plainForm = await openAdd(await modelsSection(plain.main))
  await within(plainForm).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(plainForm), 'm1')
  press(addVerb(plainForm))
  await waitFor(() => expect(sentAdd(plain.bff)).toHaveLength(1))
  expect(sentAdd(plain.bff)[0], 'the plain body is the model alone').toEqual({
    model: 'm1',
  })
  cleanup()
  const copy = await loaded({
    instanceProfile: readsInOrder([
      doc({ models: [{ id: 'm3', keys: 0 }] }),
      doc({
        models: [
          { id: 'm3', keys: 0 },
          { id: 'm1', keys: 0 },
        ],
      }),
    ]),
    instanceProfileModelAdd: () =>
      reply(201, { running: [], notConverged: [] }),
  })
  const copyForm = await openAdd(await modelsSection(copy.main))
  await within(copyForm).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(copyForm), 'm1')
  press(radio(copyForm, 'instance-profile-models-source-copy'))
  pickOption(copySelect(copyForm), pairText('A', 'M2'))
  press(addVerb(copyForm))
  await waitFor(() => expect(sentAdd(copy.bff)).toHaveLength(1))
  expect(sentAdd(copy.bff)[0], 'the copy body carries the pair ids').toEqual({
    model: 'm1',
    fromProfile: 'p1',
    fromModel: 'm2',
  })
})

test('81.5: while the add is in flight the copy select is aria-disabled and keeps its value on a refusal', async () => {
  const gate = deferred()
  const { main } = await loaded({
    instanceProfileModelAdd: () => gate.promise,
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(form), 'm1')
  press(radio(form, 'instance-profile-models-source-copy'))
  const pick = copySelect(form)
  pickOption(pick, pairText('A', 'M1'))
  const kept = pick.value
  press(addVerb(form))
  await waitFor(() =>
    expect(pick.getAttribute('aria-disabled'), 'in flight: disabled').toBe(
      'true',
    ),
  )
  gate.resolve(
    reply(422, {
      key: 'no-instance-profile-named',
      args: [],
      field: 'from',
    }),
  )
  await within(form).findByText(en('api-no-instance-profile-named'))
  expect(copySelectIn(form)!.value, 'the value is kept on the refusal').toBe(
    kept,
  )
})

test('81.5, states table (S17e review D2): while the add is in flight the Add and the Cancel buttons both carry aria-disabled', async () => {
  const gate = deferred()
  const { main } = await loaded({
    instanceProfileModelAdd: () => gate.promise,
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(form), 'm1')
  const add = addVerb(form)
  const cancel = cancelVerb(form)
  press(add)
  await waitFor(() =>
    expect(
      add.getAttribute('aria-disabled'),
      'in flight: Add is disabled',
    ).toBe('true'),
  )
  expect(
    cancel.getAttribute('aria-disabled'),
    'in flight: Cancel is disabled',
  ).toBe('true')
  gate.resolve(reply(201, { running: [], notConverged: [] }))
  await flushTasks(8)
})

// ── 81.6: the source refusals ───────────────────────────────────────────

test('81.6: a 422 no-instance-profile-named with field from shows its words under the copy select, marks it and focuses it once rendered, and leaves the radio on copy and the pair kept', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(422, {
        key: 'no-instance-profile-named',
        args: [],
        field: 'from',
      }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(form), 'm1')
  press(radio(form, 'instance-profile-models-source-copy'))
  const pick = copySelect(form)
  pickOption(pick, pairText('A', 'M1'))
  const kept = pick.value
  const text = en('api-no-instance-profile-named')
  const at = watchFocus(pick, form, text)
  press(addVerb(form))
  const error = await within(form).findByText(text)
  expect(before(pick, error), 'the words are under the copy select').toBe(true)
  expect(pick.getAttribute('aria-invalid'), 'the select is marked').toBe('true')
  expect(at.focused, 'the focus moved to the select').toBe(true)
  expect(
    at.described.some((d) => d.includes(text)),
    'the select is described by the words',
  ).toBe(true)
  expect(
    radio(form, 'instance-profile-models-source-copy').checked,
    'the radio stays on copy',
  ).toBe(true)
  expect(copySelectIn(form)!.value, 'the pair is kept').toBe(kept)
  expect(
    within(form).queryAllByRole('alert'),
    'the field error is not the form alert',
  ).toHaveLength(0)
})

test('81.6: a 422 no-instance-profile-model with field from shows api-no-instance-profile-model with the selected pair model name, not any arg the reply carries', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(422, {
        key: 'no-instance-profile-model',
        args: ['p1', 'm2'],
        field: 'from',
      }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(form), 'm1')
  press(radio(form, 'instance-profile-models-source-copy'))
  pickOption(copySelect(form), pairText('A', 'M2'))
  press(addVerb(form))
  const text = en('api-no-instance-profile-model', 'M2')
  const error = await within(form).findByText(text)
  expect(
    before(copySelect(form), error),
    'the words are under the copy select',
  ).toBe(true)
  expect(
    within(form).queryByText(en('api-no-instance-profile-model', 'm2')),
    'the model id (an arg) is never shown',
  ).toBeNull()
})

test('81.6: another key with field from shows api-other, and a no-instance-profile-named with no field still shows the target profile words in the section alert', async () => {
  const other = await loaded({
    instanceProfileModelAdd: () =>
      reply(422, { key: 'some-other-key', args: [], field: 'from' }),
  })
  const otherForm = await openAdd(await modelsSection(other.main))
  await within(otherForm).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(otherForm), 'm1')
  press(radio(otherForm, 'instance-profile-models-source-copy'))
  pickOption(copySelect(otherForm), pairText('A', 'M1'))
  press(addVerb(otherForm))
  expect(
    await within(otherForm).findByText(en('api-other', 'some-other-key')),
    'api-other with the key',
  ).toBeTruthy()
  cleanup()
  const target = await loaded({
    instanceProfileModelAdd: () =>
      reply(422, { key: 'no-instance-profile-named', args: [] }),
  })
  const targetForm = await openAdd(await modelsSection(target.main))
  await within(targetForm).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(targetForm), 'm1')
  press(radio(targetForm, 'instance-profile-models-source-copy'))
  pickOption(copySelect(targetForm), pairText('A', 'M1'))
  press(addVerb(targetForm))
  const text = en('api-no-instance-profile-named')
  const error = await within(target.main).findByText(text)
  expect(
    error.closest('[role="alert"]'),
    'with no field the words go in the section alert, the target profile path',
  ).not.toBeNull()
  expect(
    copySelectIn(targetForm)!.getAttribute('aria-invalid'),
    'the copy select is not marked',
  ).not.toBe('true')
})

// ── 81.7: success ───────────────────────────────────────────────────────

test('81.7: a 201 copy closes the form, the status is instance-profile-model-added-copied with the model and pair names, and the focus lands on the new row link', async () => {
  const { bff, main } = await loaded({
    instanceProfile: readsInOrder([
      doc({ models: [{ id: 'm3', keys: 0 }] }),
      doc({
        models: [
          { id: 'm3', keys: 0 },
          { id: 'm1', keys: 0 },
        ],
      }),
    ]),
    instanceProfileModelAdd: () =>
      reply(201, { running: [], notConverged: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(form), 'm1')
  press(radio(form, 'instance-profile-models-source-copy'))
  pickOption(copySelect(form), pairText('A', 'M2'))
  press(addVerb(form))
  await waitFor(() => expect(sentAdd(bff)).toHaveLength(1))
  await flushTasks(8)
  expect(s.querySelector('form'), 'the 201 closes the form').toBeNull()
  const sentence = en(
    'instance-profile-model-added-copied',
    'M1',
    pairText('A', 'M2'),
  )
  const status = within(s).getByText(sentence)
  expect(
    status.closest('[role="status"]'),
    'the copy status is a status line',
  ).not.toBeNull()
  const rows = [...s.querySelectorAll<HTMLElement>('tbody tr')].filter(
    (r) => !r.classList.contains('confirm-row'),
  )
  const link = within(rows[rows.length - 1]!).getByRole('link', { name: 'M1' })
  expect(document.activeElement, 'the focus is on the new row link').toBe(link)
})

// ── 81.8: close ─────────────────────────────────────────────────────────

test('81.8: Cancel and Escape close the form and reset the radio to the defaults, the pair to none and both errors to none, with no focus move', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  press(radio(form, 'instance-profile-models-source-copy'))
  pickOption(copySelect(form), pairText('A', 'M1'))
  press(addVerb(form)) // the empty model check, to set an error
  await flushTasks()
  expect(
    modelSelect(form).getAttribute('aria-invalid'),
    'an error is set',
  ).toBe('true')
  const cancel = cancelVerb(form)
  cancel.focus()
  press(cancel)
  await flushTasks()
  expect(s.querySelector('form'), 'Cancel closes the form').toBeNull()
  // Reopen: the radio is back on the defaults, the pair is none, no error.
  const form2 = await openAdd(s)
  await within(form2).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  expect(
    radio(form2, 'instance-profile-models-source-defaults').checked,
    'the radio resets to the defaults',
  ).toBe(true)
  expect(copySelectIn(form2)!.value, 'the pair resets to none').toBe('')
  expect(
    modelSelect(form2).getAttribute('aria-invalid'),
    'the errors reset',
  ).not.toBe('true')
  // Escape closes too, and moves the focus to no control.
  const form3 = await openAdd(s)
  await within(form3).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  modelSelect(form3).focus()
  fireEvent.keyDown(form3, { key: 'Escape' })
  await flushTasks()
  expect(s.querySelector('form'), 'Escape closes the form').toBeNull()
  expect(document.activeElement, 'Escape moves the focus to no control').toBe(
    document.body,
  )
})

// ── 81.9: strings ───────────────────────────────────────────────────────

test('81.9: en_US.json holds the six keys of section 3 with the brief English and no em-dash, and the test mirror copies them', () => {
  const table: Record<string, string> = strings
  const brief: Record<string, string> = {
    'instance-profile-models-source-defaults': "llama.cpp's defaults",
    'instance-profile-models-source-copy': "Another entry's settings",
    'instance-profile-models-copy-from': 'Model entry to copy',
    // 85.2: the copy choice's hint names what is copied (brief 85).
    'instance-profile-models-copy-hint':
      "Its context, GPUs, layers, batch and cache are copied. The model profile's own settings stay shared, not copied.",
    'instance-profile-models-copy-choose': 'Choose a model entry',
    'instance-profile-model-added-copied': '{0} added from {1}.',
  }
  for (const [key, english] of Object.entries(brief)) {
    expect(table[key], `${key} holds the brief English`).toBe(english)
    expect(table[key], `${key} has no em-dash`).not.toContain('\u2014')
  }
})

// ── 81.10: accessibility (the jsdom-visible parts) ──────────────────────

test('81.10: the fieldset is a group named by its legend, the radios are named by their visible labels, the tab order is the model select then the radios then the shown copy select then Add then Cancel, the hidden select takes no tab stop, and the select has its visible label', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  const set = fieldset(form)
  expect(
    set.getAttribute('aria-labelledby'),
    'the fieldset names its legend',
  ).toBeTruthy()
  const legend = document.getElementById(
    set.getAttribute('aria-labelledby')!.split(/\s+/)[0]!,
  )
  expect(legend?.textContent?.trim(), 'the legend is Start from').toBe(
    en('model-profile-start-from'),
  )
  // The radios are named by their visible labels.
  expect(
    radio(form, 'instance-profile-models-source-defaults').checked,
    'the defaults radio is named by its label and checked',
  ).toBe(true)
  expect(
    radio(form, 'instance-profile-models-source-copy'),
    'the copy radio is named by its label',
  ).toBeTruthy()
  // The tab order: model select, radios, shown copy select, Add, Cancel.
  const model = modelSelect(form)
  const copyField = copySelectIn(form)!.closest('.field')!
  const actions = saveActions(form)
  expect(before(model, set), 'the model select is before the radios').toBe(true)
  expect(before(set, copyField), 'the radios are before the copy select').toBe(
    true,
  )
  expect(
    before(copyField, actions),
    'the copy select is before Add and Cancel',
  ).toBe(true)
  expect(
    before(
      within(actions).getByRole('button', {
        name: en('instance-profile-models-add-button'),
      }),
      within(actions).getByRole('button', { name: en('confirm-cancel') }),
    ),
    'Add is before Cancel',
  ).toBe(true)
  // The hidden select takes no tab stop: with the defaults checked the CopyField
  // is hidden (the hidden attribute is what removes it from the tab order).
  expect(
    isHidden(copySelectIn(form)),
    'the copy select is hidden at rest',
  ).toBe(true)
  // The select has its visible label.
  const pick = copySelectIn(form)!
  expect(
    [...(pick.labels ?? [])].some(
      (l) =>
        (l.textContent ?? '').trim() ===
        en('instance-profile-models-copy-from'),
    ),
    'the copy select has its visible label',
  ).toBe(true)
})
