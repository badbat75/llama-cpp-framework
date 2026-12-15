// Brief 82 section 8 (slice S20b-5, fe/briefs/82-add-form-listed-models.md):
// the create-from form's carry picker and hide flag, the criteria 82.13 to
// 82.23. One test per criterion; the test name cites the criterion. The fixture
// is the worked example of 8.1's shape: the source Alpha lists its models in
// the file's order (ModelTwo, ModelOne, ModelThree), one of them used by
// another profile (the mark), one user of a model unnamed (the name-unread
// fallback), and the source itself never marks.
//
// What jsdom cannot see is left to the designer's `fe/ux` run: the geometry of
// 82.22 (the rows wrapping at 320 px and at 200 % text, no sideways scroll) and
// the three engines and the old states of 82.23; Space on a checkbox is the
// browser's own.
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
import {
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

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [] }]

/** The pool: Alpha lists ModelTwo, ModelOne, ModelThree in the file's order;
 *  Beta lists ModelFive alone. */
const POOL: InstanceProfile[] = [
  {
    id: 'src1',
    name: 'Alpha',
    server: 'default',
    models: ['m2', 'm1', 'm3'],
    usedBy: [],
  },
  {
    id: 'src2',
    name: 'Beta',
    server: 'default',
    models: ['m5'],
    usedBy: [],
  },
]

/** The names store: the models above and the one user of a model the mark
 *  names; 'ghost' stays unnamed (the name-unread fallback of 82.16). */
const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { src1: 'Alpha', src2: 'Beta', other1: 'Gamma' },
  model: {
    m1: 'ModelOne',
    m2: 'ModelTwo',
    m3: 'ModelThree',
    m5: 'ModelFive',
  },
}

/** The model list the mark reads: ModelTwo is used by Gamma and by an unnamed
 *  profile, ModelOne by Gamma and by the source, ModelThree by the source
 *  alone, ModelFive by none. */
const MODEL_POOL: ModelProfile[] = [
  {
    id: 'm1',
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: ['src1', 'other1'],
    model: '/m/m1.gguf',
  },
  {
    id: 'm2',
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: ['other1', 'ghost'],
    model: '/m/m2.gguf',
  },
  {
    id: 'm3',
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: ['src1'],
    model: '/m/m3.gguf',
  },
  {
    id: 'm5',
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: '/m/m5.gguf',
  },
]

const MODEL_LIST = '/api/profiles/model'
const CREATE = '/api/profiles/instance'

beforeEach(() => startAt('#/'))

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

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** The pool page with its create form open. */
async function openForm(options: BffOptions = {}) {
  startAt('#/profiles/instance')
  const bff = fakeBff({
    serverProfiles: SERVERS,
    instanceProfiles: POOL,
    profileNames: NAMES,
    modelProfiles: MODEL_POOL,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  const opener = await within(main).findByRole('button', {
    name: en('instance-profiles-new'),
  })
  press(opener)
  const form = await within(main).findByRole('form', {
    name: en('instance-profiles-new-title'),
  })
  return { bff, main, form }
}

function nameBox(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('textbox', {
    name: en('instance-profile-name'),
  }) as HTMLInputElement
}

function copyRadio(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('radio', {
    name: en('instance-profile-source-copy'),
  }) as HTMLInputElement
}

function copySelect(form: HTMLElement): HTMLSelectElement {
  return within(form).getByRole('combobox', {
    name: en('instance-profile-copy-from'),
  }) as HTMLSelectElement
}

async function pickSource(form: HTMLElement, source: string) {
  const select = copySelect(form)
  await waitFor(() =>
    expect([...select.options].map((o) => o.value)).toContain(source),
  )
  fireEvent.change(select, { target: { value: source } })
}

/** The copy radio checked and the source chosen, then the picker's first
 *  control: the flag (82.13's place), named by its visible label. */
async function showPicker(form: HTMLElement, source = 'src1') {
  type(nameBox(form), 'copy1')
  press(copyRadio(form))
  await pickSource(form, source)
  return carryHide(form)
}

/** The hide flag: the Check reused, named by its visible text. */
function carryHide(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('checkbox', {
    name: en('instance-profile-models-add-hide'),
  }) as HTMLInputElement
}

/** The picker's lead paragraph. */
function leadP(form: HTMLElement): HTMLElement {
  return within(form).getByText(en('instance-profile-copy-carried'))
}

/** The picker's list. */
function carryList(form: HTMLElement): HTMLElement {
  return within(form).getByRole('list')
}

/** The li of the candidate named `name`, found by its checkbox. */
function rowOf(form: HTMLElement, name: string): HTMLElement {
  const box = within(form).getByRole('checkbox', { name })
  const li = box.closest('li')
  expect(li, 'the checkbox sits in a li').not.toBeNull()
  return li as HTMLElement
}

/** The muted mark span of a row, when it has one. */
function markOf(li: HTMLElement): HTMLElement | null {
  return li.querySelector('span.muted')
}

function createButton(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', { name: en('create-button') })
}

function cancelButton(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', { name: en('create-cancel') })
}

function creates(bff: ReturnType<typeof fakeBff>): unknown[] {
  return bff.to('POST', CREATE).map((c) => c.body)
}

/** The checked state of every candidate row, in the list's order. */
function picks(list: HTMLElement): boolean[] {
  return within(list)
    .getAllByRole('checkbox')
    .map((b) => (b as HTMLInputElement).checked)
}

// ── 82.13: the picker's place and shape ─────────────────────────────────

test('82.13: with the copy radio checked and Alpha chosen (listing ModelTwo, ModelOne, ModelThree in the file order), after the CopyField the form holds the unchecked flag with id -carry-hide named by its visible label, the lead p, and a ul.check-list with role list of one li per candidate in the file order, each label.check with a checked input and the model name, then the mark when in use, and no new class', async () => {
  const { bff, form } = await openForm()
  await showPicker(form)
  await quiet(bff)
  const flag = carryHide(form)
  expect(flag.id, 'the flag carries the form id and -carry-hide').toBe(
    `${nameBox(form).id}-carry-hide`,
  )
  expect(flag.getAttribute('type'), 'a native checkbox').toBe('checkbox')
  expect(flag.checked, 'unchecked (the default explains)').toBe(false)
  expect(
    flag.closest('label')?.classList.contains('check'),
    'the Check reused: a label.check',
  ).toBe(true)
  const lead = leadP(form)
  expect(lead.tagName, 'a plain p').toBe('P')
  expect(lead.className, 'no class of its own').toBe('')
  const list = carryList(form)
  expect(list.className, 'the existing check-list family').toBe('check-list')
  expect(list.getAttribute('role'), 'a list to assistive technology').toBe(
    'list',
  )
  const copyField = copySelect(form).closest('.field')
  expect(copyField, 'the CopyField is there').not.toBeNull()
  expect(before(copyField!, flag), 'the flag follows the CopyField').toBe(true)
  expect(before(flag, lead), 'the lead follows the flag').toBe(true)
  expect(before(lead, list), 'the list follows the lead').toBe(true)
  const items = within(list).getAllByRole('listitem')
  expect(items, 'one li per candidate').toHaveLength(3)
  expect(
    items.map((li) =>
      within(li).getByRole('checkbox').closest('label')?.textContent?.trim(),
    ),
    'the source file order, each named by the names store',
  ).toEqual(['ModelTwo', 'ModelOne', 'ModelThree'])
  for (const li of items) {
    const box = within(li).getByRole('checkbox') as HTMLInputElement
    expect(box.getAttribute('type'), 'a native checkbox').toBe('checkbox')
    expect(box.checked, 'every candidate checked').toBe(true)
    expect(li.className, 'a plain li').toBe('')
    expect(box.closest('label')?.className, 'label.check').toBe('check')
  }
  // The marks: ModelTwo is used by Gamma and by an unnamed profile, ModelOne
  // by Gamma (the source does not mark), ModelThree by the source alone.
  const m2mark = markOf(items[0]!)
  expect(m2mark, 'ModelTwo carries the mark').not.toBeNull()
  expect(m2mark!.classList.contains('muted'), 'span.muted').toBe(true)
  expect(m2mark!.textContent).toContain(en('instance-profile-copy-in-use'))
  expect(
    within(items[0]!)
      .getAllByRole('link')
      .map((l) => l.textContent?.trim()),
    'one link per user, pool order, the unnamed by its fallback',
  ).toEqual(['Gamma', en('name-unread')])
  expect(
    within(items[0]!)
      .getAllByRole('link')
      .map((l) => l.getAttribute('href')),
    'each link to the profile that uses it',
  ).toEqual([instanceProfileHref('other1'), instanceProfileHref('ghost')])
  expect(
    before(within(items[0]!).getByRole('checkbox'), m2mark!),
    'the mark after the name',
  ).toBe(true)
  expect(markOf(items[1]!), 'ModelOne carries the mark').not.toBeNull()
  expect(
    within(items[1]!)
      .getAllByRole('link')
      .map((l) => l.textContent?.trim()),
  ).toEqual(['Gamma'])
  expect(
    markOf(items[2]!),
    'ModelThree, used by the source alone: no mark',
  ).toBeNull()
})

// ── 82.14: default all, order, reset ────────────────────────────────────

test('82.14: every candidate is checked when the picker shows, in the source file order; unchecking one and changing the source resets the pick to all checked', async () => {
  const { form } = await openForm()
  await showPicker(form)
  expect(picks(carryList(form)), 'all checked when the picker shows').toEqual([
    true,
    true,
    true,
  ])
  press(within(form).getByRole('checkbox', { name: 'ModelOne' }))
  expect(picks(carryList(form)), 'the uncheck applies').toEqual([
    true,
    false,
    true,
  ])
  await pickSource(form, 'src2')
  const list2 = carryList(form)
  expect(
    within(list2)
      .getAllByRole('listitem')
      .map((li) =>
        within(li).getByRole('checkbox').closest('label')?.textContent?.trim(),
      ),
    'the new source lists its models',
  ).toEqual(['ModelFive'])
  expect(picks(list2), 'the pick reset to all checked').toEqual([true])
})

// ── 82.15: the wire ─────────────────────────────────────────────────────

test('82.15: the copy posts {name, from} with carry absent while every candidate is checked and carry the checked ids in the file order once any is unchecked, nothing else in the body; the 201 lands on the new profile, and Cancel and Escape close as today', async () => {
  // (a) every candidate checked: today's body, no carry; the 201 moves the page.
  const a = await openForm({
    instanceProfile: () =>
      reply(200, {
        id: 'copy1',
        name: 'copy1',
        server: 'default',
        models: [],
        usedBy: [],
        revision: 'r1',
      }),
  })
  type(nameBox(a.form), 'copy1')
  press(copyRadio(a.form))
  await pickSource(a.form, 'src1')
  press(createButton(a.form))
  await waitFor(() => expect(creates(a.bff)).toHaveLength(1))
  expect(
    creates(a.bff)[0],
    'the copy posts {name, from}, carry absent',
  ).toEqual({ name: 'copy1', from: 'src1' })
  await waitFor(() =>
    expect(window.location.hash).toBe(instanceProfileHref('copy1')),
  )
  cleanup()
  // (b) one unchecked: carry holds the checked ids in the file order.
  const b = await openForm()
  await showPicker(b.form)
  await quiet(b.bff)
  press(within(b.form).getByRole('checkbox', { name: 'ModelTwo' }))
  press(createButton(b.form))
  await waitFor(() => expect(creates(b.bff)).toHaveLength(1))
  expect(
    creates(b.bff)[0],
    'carry: the checked ids in the file order, nothing else',
  ).toEqual({ name: 'copy1', from: 'src1', carry: ['m1', 'm3'] })
  cleanup()
  // (c) the close as today: Cancel, and Escape.
  const c = await openForm()
  press(cancelButton(c.form))
  await flushTasks()
  expect(
    within(c.main).queryByRole('form', {
      name: en('instance-profiles-new-title'),
    }),
    'Cancel closes',
  ).toBeNull()
  press(document.getElementById('instance-profiles-new')!)
  const form2 = await within(c.main).findByRole('form', {
    name: en('instance-profiles-new-title'),
  })
  fireEvent.keyDown(form2, { key: 'Escape' })
  await flushTasks()
  expect(
    within(c.main).queryByRole('form', {
      name: en('instance-profiles-new-title'),
    }),
    'Escape closes',
  ).toBeNull()
})

// ── 82.16: the mark and its read ────────────────────────────────────────

test('82.16: a candidate whose usedBy minus the source names others carries the mark with one link per user in pool order; one GET /api/profiles/model when the copy radio is first checked, kept for the form life, dropped at close; a 401 or a malformed body shows no mark and no line', async () => {
  // (a) the read's lifecycle and the marks.
  const { bff, main, form } = await openForm()
  await quiet(bff)
  expect(
    bff.to('GET', MODEL_LIST),
    'opening sends no model-list read',
  ).toHaveLength(0)
  press(copyRadio(form))
  await quiet(bff)
  expect(
    bff.to('GET', MODEL_LIST),
    'the first copy-radio check reads once',
  ).toHaveLength(1)
  await pickSource(form, 'src1')
  await quiet(bff)
  expect(
    bff.to('GET', MODEL_LIST),
    'the source change keeps the read',
  ).toHaveLength(1)
  // Toggling the radios does not read again.
  press(
    within(form).getByRole('radio', {
      name: en('instance-profile-source-new'),
    }),
  )
  press(copyRadio(form))
  await quiet(bff)
  expect(
    bff.to('GET', MODEL_LIST),
    'the next copy-radio check keeps the read',
  ).toHaveLength(1)
  const items = within(carryList(form)).getAllByRole('listitem')
  expect(
    within(items[0]!)
      .getAllByRole('link')
      .map((l) => l.textContent?.trim()),
    'ModelTwo: Gamma then the unnamed, the source out',
  ).toEqual(['Gamma', en('name-unread')])
  expect(
    within(items[1]!)
      .getAllByRole('link')
      .map((l) => l.getAttribute('href')),
    'ModelOne: Gamma alone',
  ).toEqual([instanceProfileHref('other1')])
  expect(markOf(items[2]!), 'ModelThree, the source alone: no mark').toBeNull()
  // (b) dropped at close: the next opening reads again.
  press(cancelButton(form))
  await flushTasks()
  press(document.getElementById('instance-profiles-new')!)
  const form2 = await within(main).findByRole('form', {
    name: en('instance-profiles-new-title'),
  })
  press(copyRadio(form2))
  await quiet(bff)
  expect(
    bff.to('GET', MODEL_LIST),
    'the next opening reads again',
  ).toHaveLength(2)
  cleanup()
  // (c) a failure: no mark, no line, and the picker itself stands.
  for (const [label, options] of [
    [
      'a 401',
      {
        modelProfiles: () => reply(401, { key: 'session-required', args: [] }),
      },
    ],
    ['a malformed body', { modelProfiles: () => reply(200, { nope: true }) }],
  ] as [string, BffOptions][]) {
    const f = await openForm(options)
    await showPicker(f.form)
    await quiet(f.bff)
    const list = carryList(f.form)
    expect(
      within(list).getAllByRole('listitem'),
      `${label}: the picker stands`,
    ).toHaveLength(3)
    for (const li of within(list).getAllByRole('listitem'))
      expect(markOf(li), `${label}: no mark`).toBeNull()
    expect(
      within(f.form).queryByText(en('instance-profile-copy-in-use')),
      `${label}: no line`,
    ).toBeNull()
    expect(within(f.form).queryByRole('alert'), `${label}: no alert`).toBeNull()
    cleanup()
  }
})

// ── 82.17: the flag ─────────────────────────────────────────────────────

test('82.17: checked drops the lead and the ul from the DOM, the flag stays and the pick is kept; unchecked brings both back; the flag is client-side only, unchecked on every opening; toggling sends nothing and moves no focus', async () => {
  const { bff, form } = await openForm()
  await showPicker(form)
  await quiet(bff)
  // Uncheck one: the pick the flag must keep.
  press(within(form).getByRole('checkbox', { name: 'ModelOne' }))
  const flag = carryHide(form)
  const n = bff.calls.length
  press(flag)
  expect(flag.checked, 'checked').toBe(true)
  expect(document.activeElement, 'checking moves no focus').toBe(flag)
  expect(
    within(form).queryByText(en('instance-profile-copy-carried')),
    'the lead is gone',
  ).toBeNull()
  expect(within(form).queryByRole('list'), 'the list is gone').toBeNull()
  expect(carryHide(form), 'the flag stays').toBeTruthy()
  await quiet(bff)
  expect(bff.calls.length, 'toggling sends nothing').toBe(n)
  press(flag)
  expect(flag.checked, 'unchecked again').toBe(false)
  expect(document.activeElement, 'unchecking moves no focus').toBe(flag)
  expect(leadP(form), 'the lead returns').toBeTruthy()
  expect(picks(carryList(form)), 'the pick is kept').toEqual([
    true,
    false,
    true,
  ])
  // The flag is client-side: checked, the create body carries no field of it.
  press(flag)
  press(createButton(form))
  await waitFor(() => expect(creates(bff)).toHaveLength(1))
  expect(creates(bff)[0], 'no wire field carries the flag').toEqual({
    name: 'copy1',
    from: 'src1',
    carry: ['m2', 'm3'],
  })
  cleanup()
  // Unchecked on every opening: the form mounts fresh.
  const second = await openForm()
  await showPicker(second.form)
  expect(carryHide(second.form).checked, 'unchecked on the next opening').toBe(
    false,
  )
})

// ── 82.18: the empty pick ───────────────────────────────────────────────

test('82.18: with every candidate unchecked Create answers field-error-choose under the ul (FieldError id -carry-error), the focus on the picker first checkbox and nothing sent; the check sits after the source choose check', async () => {
  // (a) the source check first: no source chosen, Create answers the copy
  // select, and no picker error exists.
  const a = await openForm()
  type(nameBox(a.form), 'copy1')
  press(copyRadio(a.form))
  press(createButton(a.form))
  await flushTasks()
  const select = copySelect(a.form)
  const chooseA = within(a.form).getByText(en('field-error-choose'))
  expect(before(select, chooseA), 'the words are under the copy select').toBe(
    true,
  )
  expect(document.activeElement, 'the focus is on the copy select').toBe(select)
  expect(
    within(a.form).queryByText(en('instance-profile-copy-carried')),
    'no picker, no carry error',
  ).toBeNull()
  await quiet(a.bff)
  expect(creates(a.bff), 'nothing sent').toHaveLength(0)
  cleanup()
  // (b) every candidate unchecked: the carry check answers.
  const b = await openForm()
  await showPicker(b.form)
  for (const name of ['ModelTwo', 'ModelOne', 'ModelThree'])
    press(within(b.form).getByRole('checkbox', { name }))
  expect(picks(carryList(b.form)), 'every candidate unchecked').toEqual([
    false,
    false,
    false,
  ])
  press(createButton(b.form))
  const error = await within(b.form).findByText(en('field-error-choose'))
  expect(
    document.getElementById(`${nameBox(b.form).id}-carry-error`),
    'the FieldError carries the id',
  ).toBe(error)
  expect(before(carryList(b.form), error), 'the words are under the ul').toBe(
    true,
  )
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(b.form).getByRole('checkbox', { name: 'ModelTwo' }),
    ),
  )
  await quiet(b.bff)
  expect(creates(b.bff), 'nothing sent').toHaveLength(0)
})

// ── 82.19: the 422 on carry ─────────────────────────────────────────────

test('82.19: a 422 with field carry answering no-instance-profile-model shows api-no-instance-profile-model naming the model from the names store, never the raw arg; any other key shows api-other with the key; the words are under the ul, the focus on the first checkbox and the pick kept', async () => {
  const a = await openForm({
    instanceProfileCreate: () =>
      reply(422, {
        key: 'no-instance-profile-model',
        args: ['m2'],
        field: 'carry',
      }),
  })
  await showPicker(a.form)
  await quiet(a.bff)
  // Uncheck ModelThree: the pick the 422 must keep.
  press(within(a.form).getByRole('checkbox', { name: 'ModelThree' }))
  press(createButton(a.form))
  const text = en('api-no-instance-profile-model', 'ModelTwo')
  const error = await within(a.form).findByText(text)
  expect(before(carryList(a.form), error), 'the words are under the ul').toBe(
    true,
  )
  expect(
    error.textContent,
    'the names store name, never the raw arg',
  ).not.toContain('m2')
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(a.form).getByRole('checkbox', { name: 'ModelTwo' }),
    ),
  )
  expect(picks(carryList(a.form)), 'the pick is kept').toEqual([
    true,
    true,
    false,
  ])
  cleanup()
  const b = await openForm({
    instanceProfileCreate: () =>
      reply(422, { key: 'carry-refused', field: 'carry' }),
  })
  await showPicker(b.form)
  await quiet(b.bff)
  press(createButton(b.form))
  const other = en('api-other', 'carry-refused')
  const errorB = await within(b.form).findByText(other)
  expect(before(carryList(b.form), errorB), 'the words are under the ul').toBe(
    true,
  )
})

// ── 82.20: the picker's absence ─────────────────────────────────────────

test('82.20: a source whose row lists no model, an unnamed entry, or unread names shows no flag, no lead and no ul, and the copy posts {name, from} carrying every entry; a source listing named models shows the picker', async () => {
  // (0) the control: a source listing named models shows the picker.
  const ctrl = await openForm()
  await showPicker(ctrl.form)
  expect(carryHide(ctrl.form), 'the picker shows').toBeTruthy()
  cleanup()
  // (a) a source with no model at all.
  const a = await openForm({
    instanceProfiles: [
      { id: 'src0', name: 'Zero', server: 'default', models: [], usedBy: [] },
    ],
  })
  press(copyRadio(a.form))
  await pickSource(a.form, 'src0')
  expect(
    within(a.form).queryByRole('checkbox', {
      name: en('instance-profile-models-add-hide'),
    }),
    'no flag',
  ).toBeNull()
  expect(
    within(a.form).queryByText(en('instance-profile-copy-carried')),
    'no lead',
  ).toBeNull()
  expect(within(a.form).queryByRole('list'), 'no list').toBeNull()
  type(nameBox(a.form), 'copy1')
  press(createButton(a.form))
  await waitFor(() => expect(creates(a.bff)).toHaveLength(1))
  expect(creates(a.bff)[0], 'the copy posts {name, from}').toEqual({
    name: 'copy1',
    from: 'src0',
  })
  cleanup()
  // (b) an unnamed entry: the picker hides, the copy carries every entry.
  const b = await openForm({
    instanceProfiles: [
      {
        id: 'src3',
        name: 'Three',
        server: 'default',
        models: ['m1', 'm9'],
        usedBy: [],
      },
    ],
  })
  press(copyRadio(b.form))
  await pickSource(b.form, 'src3')
  expect(
    within(b.form).queryByRole('checkbox', {
      name: en('instance-profile-models-add-hide'),
    }),
    'no flag',
  ).toBeNull()
  expect(
    within(b.form).queryByText(en('instance-profile-copy-carried')),
    'no lead',
  ).toBeNull()
  expect(within(b.form).queryByRole('list'), 'no list').toBeNull()
  expect(
    within(b.form).queryByRole('checkbox', { name: 'ModelOne' }),
    'the named entry is not offered either',
  ).toBeNull()
  expect(
    within(b.form).queryByText('m9'),
    'the unnamed id shows nowhere',
  ).toBeNull()
  type(nameBox(b.form), 'copy1')
  press(createButton(b.form))
  await waitFor(() => expect(creates(b.bff)).toHaveLength(1))
  expect(creates(b.bff)[0]).toEqual({ name: 'copy1', from: 'src3' })
  cleanup()
  // (c) the names read unread: the model map empty, the picker hides.
  const c = await openForm({
    profileNames: {
      server: { default: 'Default' },
      instance: { src1: 'Alpha' },
      model: {},
    },
  })
  press(copyRadio(c.form))
  await pickSource(c.form, 'src1')
  expect(
    within(c.form).queryByRole('checkbox', {
      name: en('instance-profile-models-add-hide'),
    }),
    'no flag',
  ).toBeNull()
  expect(
    within(c.form).queryByText(en('instance-profile-copy-carried')),
    'no lead',
  ).toBeNull()
  expect(within(c.form).queryByRole('list'), 'no list').toBeNull()
})

// ── 82.21: accessibility (the jsdom-visible parts) ──────────────────────

test('82.21: the list is announced as a list with its item count, each checkbox is named by its visible label with the mark read after it, the flag is named by its visible label, the tab order is the copy select, the flag, the checkboxes and their marks, Create, Cancel, and the checkboxes are native', async () => {
  const { bff, form } = await openForm()
  await showPicker(form)
  await quiet(bff)
  const list = carryList(form)
  const items = within(list).getAllByRole('listitem')
  expect(items, 'the item count is announced').toHaveLength(3)
  ;['ModelTwo', 'ModelOne', 'ModelThree'].forEach((name, i) => {
    const li = items[i]!
    const box = within(li).getByRole('checkbox', { name })
    expect(
      box.closest('label')?.textContent?.trim(),
      `named by its visible label: ${name}`,
    ).toBe(name)
    const mark = markOf(li)
    if (mark !== null)
      expect(before(box, mark), `the mark reads after ${name}`).toBe(true)
  })
  const flag = carryHide(form)
  expect(
    flag.getAttribute('type'),
    'native: the browser toggles it with Space',
  ).toBe('checkbox')
  expect(
    flag.closest('label')?.textContent?.trim(),
    'the flag is named by its visible label',
  ).toBe(en('instance-profile-models-add-hide'))
  const select = copySelect(form)
  expect(before(select, flag), 'the copy select, then the flag').toBe(true)
  expect(before(flag, items[0]!), 'the flag, then the checkboxes').toBe(true)
  expect(before(items[0]!, items[1]!), 'the checkboxes in order').toBe(true)
  expect(before(items[1]!, items[2]!), 'and their marks with them').toBe(true)
  expect(before(items[2]!, createButton(form)), 'then Create').toBe(true)
  expect(before(createButton(form), cancelButton(form)), 'then Cancel').toBe(
    true,
  )
})

// ── 82.22: responsive (the DOM shape the reflow acts on) ────────────────

test('82.22: each row holds the name and the mark as its two pieces (the li starts with its label.check and ends with the mark span.muted, the mark never nested in the label), on the existing check-list family; the 320 px geometry is the designer browsers', async () => {
  const { bff, form } = await openForm()
  await showPicker(form)
  await quiet(bff)
  const list = carryList(form)
  expect(list.className, 'the family the sheet reflows').toBe('check-list')
  for (const li of within(list).getAllByRole('listitem')) {
    const label = li.querySelector('label.check')
    expect(label, 'the name in a label.check').not.toBeNull()
    expect(li.firstElementChild, 'the row starts with the name').toBe(label)
    const mark = markOf(li)
    if (mark !== null) {
      expect(li.lastElementChild, 'the row ends with the mark').toBe(mark)
      expect(mark.parentElement, 'the mark is the row, not in the label').toBe(
        li,
      )
    }
  }
})

// ── 82.23: the UX check state (the DOM shape it reads) ──────────────────

test('82.23: the 8.5 state chain (the opener, the copy radio, the source chosen) lands on main form ul.check-list li input[type=checkbox] with three, the marks and the flag included', async () => {
  const { bff, form } = await openForm()
  await showPicker(form)
  await quiet(bff)
  const boxes = document.querySelectorAll(
    'main form ul.check-list li input[type="checkbox"]',
  )
  expect(boxes, 'the state expects three checkboxes').toHaveLength(3)
  expect(carryHide(form), 'the flag is in the state').toBeTruthy()
  expect(
    markOf(rowOf(form, 'ModelTwo')),
    'the marks are in the state',
  ).not.toBeNull()
})

// ── The review round: the D1 pin and the designer's defects 1 and 2 ─────
// Defect 3 (the list touches the buttons) is a CSS spacing rule with no
// jsdom-testable behaviour; the designer's fe/ux check covers it.

test('82.15: a recheck keeps the source file order, uncheck ModelTwo and ModelThree then recheck ModelTwo and Create posts carry [m2, m1], neither sorted nor appended (S20b-5 review D1 pin)', async () => {
  const { bff, form } = await openForm()
  await showPicker(form)
  await quiet(bff)
  press(within(form).getByRole('checkbox', { name: 'ModelTwo' }))
  press(within(form).getByRole('checkbox', { name: 'ModelThree' }))
  expect(picks(carryList(form)), 'only ModelOne stays').toEqual([
    false,
    true,
    false,
  ])
  press(within(form).getByRole('checkbox', { name: 'ModelTwo' }))
  expect(picks(carryList(form)), 'the recheck applies').toEqual([
    true,
    true,
    false,
  ])
  press(createButton(form))
  await waitFor(() => expect(creates(bff)).toHaveLength(1))
  expect(
    creates(bff)[0],
    'carry in the file order, neither sorted nor appended',
  ).toEqual({ name: 'copy1', from: 'src1', carry: ['m2', 'm1'] })
})

test('82.18: the empty pick with the flag checked is no dead end, the second Create unchecks the flag and the list returns with the words and the focus on the first candidate, nothing posted (S20b-5 review defect 1a)', async () => {
  const { bff, form } = await openForm()
  await showPicker(form)
  await quiet(bff)
  // The 82.18 baseline, the flag unchecked: the words answer, nothing posts.
  for (const name of ['ModelTwo', 'ModelOne', 'ModelThree'])
    press(within(form).getByRole('checkbox', { name }))
  expect(picks(carryList(form)), 'every candidate unchecked').toEqual([
    false,
    false,
    false,
  ])
  press(createButton(form))
  expect(
    await within(form).findByText(en('field-error-choose')),
    'the baseline: the words answer the empty pick',
  ).toBeTruthy()
  await quiet(bff)
  expect(creates(bff), 'the baseline: nothing posted').toHaveLength(0)
  // The flag checked and Create again: the words and the focus come with it.
  const flag = carryHide(form)
  press(flag)
  expect(flag.checked, 'the flag checked').toBe(true)
  press(createButton(form))
  await waitFor(() =>
    expect(flag.checked, 'the flag is unchecked again').toBe(false),
  )
  expect(
    within(form).getAllByRole('listitem'),
    'the list is back with its three rows',
  ).toHaveLength(3)
  expect(
    within(form).getByText(en('field-error-choose')),
    'the words render with the list',
  ).toBeTruthy()
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(form).getByRole('checkbox', { name: 'ModelTwo' }),
    ),
  )
  await quiet(bff)
  expect(creates(bff), 'nothing posted, twice over').toHaveLength(0)
})

test('82.18: a non-carry error with the flag checked leaves the flag checked and the picker hidden, the error flush clearing the flag only for a carry error (S20b-5 review defect 1a, the non-carry guard)', async () => {
  const { bff, form } = await openForm()
  await showPicker(form)
  await quiet(bff)
  const flag = carryHide(form)
  press(flag)
  expect(flag.checked, 'the flag checked, the picker hidden').toBe(true)
  expect(
    within(form).queryByRole('list'),
    'the list is out of the DOM',
  ).toBeNull()
  type(nameBox(form), '')
  press(createButton(form))
  expect(
    await within(form).findByText(en('field-error-required')),
    'the name error answers: the flush ran',
  ).toBeTruthy()
  expect(flag.checked, 'the flag stays checked: the guard is carry-only').toBe(
    true,
  )
  expect(within(form).queryByRole('list'), 'the picker stays hidden').toBeNull()
  await quiet(bff)
  expect(creates(bff), 'nothing sent').toHaveLength(0)
})

test('82.19: the 422 on carry with the flag checked unchecks the flag, the list returns with the words and the focus lands, the refused POST carried the reduced carry and the pick stays reduced (S20b-5 review defect 1b)', async () => {
  const { bff, form } = await openForm({
    instanceProfileCreate: () =>
      reply(422, {
        key: 'no-instance-profile-model',
        args: ['m2'],
        field: 'carry',
      }),
  })
  await showPicker(form)
  await quiet(bff)
  // Uncheck ModelThree: the pick the 422 flush must keep.
  press(within(form).getByRole('checkbox', { name: 'ModelThree' }))
  const flag = carryHide(form)
  press(flag)
  expect(flag.checked, 'the flag checked').toBe(true)
  press(createButton(form))
  const text = en('api-no-instance-profile-model', 'ModelTwo')
  await waitFor(() => {
    expect(flag.checked, 'the flag is unchecked again').toBe(false)
    expect(within(form).queryByRole('list'), 'the list is back').not.toBeNull()
    expect(within(form).queryByText(text), 'the words render').not.toBeNull()
  })
  expect(
    within(form).getAllByRole('listitem'),
    'the list is back with its three rows',
  ).toHaveLength(3)
  expect(creates(bff)[0], 'the refused POST carried the reduced carry').toEqual(
    { name: 'copy1', from: 'src1', carry: ['m2', 'm1'] },
  )
  expect(picks(carryList(form)), 'the pick is kept reduced').toEqual([
    true,
    true,
    false,
  ])
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(form).getByRole('checkbox', { name: 'ModelTwo' }),
    ),
  )
  await quiet(bff)
  expect(creates(bff), 'only the refused POST went out').toHaveLength(1)
})

test('82.21: while the carry error is on screen every candidate checkbox is described by it (aria-describedby, the error element under its id); with no error the attribute is absent (S20b-5 review defect 2)', async () => {
  const { bff, form } = await openForm()
  await showPicker(form)
  await quiet(bff)
  const errorId = `${nameBox(form).id}-carry-error`
  // The control: with no carry error the attribute is absent on all three.
  for (const box of within(carryList(form)).getAllByRole('checkbox'))
    expect(
      box.getAttribute('aria-describedby'),
      'with no carry error the attribute is absent',
    ).toBeNull()
  // The error on screen: an empty pick, Create.
  for (const name of ['ModelTwo', 'ModelOne', 'ModelThree'])
    press(within(form).getByRole('checkbox', { name }))
  press(createButton(form))
  const error = await within(form).findByText(en('field-error-choose'))
  expect(
    document.getElementById(errorId),
    'the error element under its id holds the words',
  ).toBe(error)
  for (const box of within(carryList(form)).getAllByRole('checkbox'))
    expect(
      box.getAttribute('aria-describedby'),
      'every candidate checkbox is described by the error',
    ).toBe(errorId)
})
