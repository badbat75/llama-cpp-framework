// Brief 82 (slice S20a, fe/briefs/82-add-form-listed-models.md): the add form
// names the listed model profiles below the Model profile field, with the hide
// flag of the user's 2026-12-14. One test per criterion 82.1 to 82.10; the test
// name cites the criterion. The fixture is the worked example of the brief's
// 1.1: the profile 8af019de lists 1ffa699d (Qwen4-35B-A3B-Q8_0), the pool
// offers one unlisted named model beside it, and a copy pair (81's shape) so
// the form holds its radios too.
//
// What jsdom cannot see is left to the designer's `fe/ux` run: the responsive
// geometry of 82.11 and the Space and Enter behaviour of 82.10 (native browser
// behaviour, pinned in the `instance-profile-add-listed` state).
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
  EN,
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

/** The profile every test opens, and its routes (IP4's paths). */
const PROFILE = '8af019de'
const READ = `/api/profiles/instance/${PROFILE}`
const MODELS_POST = `${READ}/models`
/** The copy-source read: the pool, issued at each opening of the form (81.2). */
const POOL_READ = '/api/profiles/instance'

/** The worked example: the profile lists 1ffa699d, Qwen4-35B-A3B-Q8_0. */
const LISTED = '1ffa699d'
const LISTED_NAME = 'Qwen4-35B-A3B-Q8_0'
/** A second listed model, for the read order of 82.2. */
const LISTED2 = '3c8d52be'
const LISTED2_NAME = 'Mistral-Nemo-12B'
/** A listed model the names store does not name: out of the block (82.2). */
const LISTED_UNNAMED = '4e9f01a7'
/** The unlisted named model the select offers. */
const UNLISTED = '2f6a90c4'
const UNLISTED_NAME = 'Gemma3-4B'
/** An unlisted model the names store does not name (82.5, 28 V2b.3). */
const UNNAMED = '5b0a73d9'

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

/** The names store: the server the profile runs, the four models above except
 *  the two unnamed, and the copy pair's profile and model (81's shape). */
const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { p1: 'A' },
  model: {
    [LISTED]: LISTED_NAME,
    [LISTED2]: LISTED2_NAME,
    [UNLISTED]: UNLISTED_NAME,
    m1: 'M1',
  },
}

/** The copy-source pool: p1 (named A by the store) lists m1 (named M1). */
const POOL: InstanceProfile[] = [
  { id: 'p1', server: 'default', models: ['m1'], usedBy: [] },
]

/** One row of the model pool the add lists. */
function poolRow(id: string, over: Partial<ModelProfile> = {}): ModelProfile {
  return {
    id,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: id === LISTED ? [PROFILE] : [],
    model: `/m/${id}.gguf`,
    ...over,
  }
}

/** The model pool: the listed one and the offered one. The tests that need the
 *  extra rows (82.2, 82.5) name their own pool. */
const MODEL_POOL: ModelProfile[] = [poolRow(LISTED), poolRow(UNLISTED)]

/** The page's read: the contract's body, over `over`. */
function doc(over: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [{ id: LISTED, keys: 0 }],
    usedBy: [],
    revision: 'r1',
    ...over,
  }
}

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

/** The copy select, found by its visible label; it is returned even while the
 *  CopyField is mounted behind `hidden`, which the role tree skips (81). */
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

function saveActions(form: HTMLElement): HTMLElement {
  const row = form.querySelector('.save-actions')
  expect(row, 'the form ends with a .save-actions row').not.toBeNull()
  return row as HTMLElement
}

/** The hide flag: the Check reused, named by its visible text. */
function hideFlag(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('checkbox', {
    name: en('instance-profile-models-add-hide'),
  }) as HTMLInputElement
}

/** The block's lead paragraph. */
function lead(form: HTMLElement): HTMLElement {
  return within(form).getByText(en('instance-profile-models-already'))
}

/** The block's list of the listed models. */
function listedList(form: HTMLElement): HTMLElement {
  return within(form).getByRole('list')
}

/** The field's id, read off the select's (`${fieldId}-add-control`). */
function fieldIdOf(form: HTMLElement): string {
  return modelSelect(form).id.replace(/-add-control$/, '')
}

function sentAdd(bff: ReturnType<typeof fakeBff>): unknown[] {
  return bff.calls
    .filter((c) => c.method === 'POST' && c.path === MODELS_POST)
    .map((c) => c.body)
}

/** The English of a key the EN mirror does not carry, read from
 *  strings/en_US.json (26.8's `words`): the page shows what the file says. */
function words(key: string): string {
  return (strings as Record<string, string>)[key] ?? `[${key}]`
}

// ── 82.1: the block's place and shape ───────────────────────────────────

test('82.1: with a named listed model L and an unlisted named model U the open form holds the h3, the status p, the field with the select (U offered), the flag, the lead, the ul with L, the Start from fieldset and CopyField, and the .save-actions, in that order, and the block is no field and no new class', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  const h3 = within(form).getByRole('heading', {
    level: 3,
    name: en('instance-profile-models-add-title'),
  })
  const statusP = within(form).getByRole('status')
  const select = modelSelect(form)
  const field = select.closest('.field')
  expect(field, 'the select sits in a .field').not.toBeNull()
  expect(
    [...select.options].map((o) => o.value),
    'the choose option, then the unlisted named model',
  ).toEqual(['', UNLISTED])
  expect(
    [...select.options].map((o) => (o.textContent ?? '').trim()),
    'the option texts: the choose words, then the name',
  ).toEqual([words('instance-profile-models-add-choose'), UNLISTED_NAME])
  const flag = hideFlag(form)
  expect(flag.id, 'the flag carries the field id and -add-hide').toBe(
    `${fieldIdOf(form)}-add-hide`,
  )
  expect(
    flag.closest('label')?.classList.contains('check'),
    'the Check reused: a label.check',
  ).toBe(true)
  const leadP = lead(form)
  const list = listedList(form)
  expect(list.className, 'a plain ul: no class of its own').toBe('')
  expect(list.closest('.field'), 'the block is not inside a .field').toBeNull()
  const set = fieldset(form)
  const copyField = copySelectIn(form)?.closest('.field')
  expect(copyField, 'the pair is offered').not.toBeNull()
  const actions = saveActions(form)
  expect(before(h3, statusP), 'the status p follows the h3').toBe(true)
  expect(before(statusP, field!), 'the field follows the status p').toBe(true)
  expect(before(field!, flag), 'the flag follows the field').toBe(true)
  expect(before(flag, leadP), 'the lead follows the flag').toBe(true)
  expect(before(leadP, list), 'the ul follows the lead').toBe(true)
  expect(before(list, set), 'the fieldset follows the ul').toBe(true)
  expect(before(set, copyField!), 'the CopyField follows the fieldset').toBe(
    true,
  )
  expect(before(copyField!, actions), 'the .save-actions row is last').toBe(
    true,
  )
})

// ── 82.2: the rows ──────────────────────────────────────────────────────

test('82.2: the ul holds exactly the listed models the names store names, in the page read order, each link named by its name and href the entry route, no id anywhere in the block, the unnamed listed model out, and the select unchanged', async () => {
  const { main } = await loaded({
    modelProfiles: [
      poolRow(LISTED),
      poolRow(UNLISTED),
      poolRow(LISTED2),
      poolRow(LISTED_UNNAMED),
    ],
    instanceProfile: () =>
      reply(
        200,
        doc({
          models: [
            { id: LISTED2, keys: 0 },
            { id: LISTED, keys: 0 },
            { id: LISTED_UNNAMED, keys: 0 },
          ],
        }),
      ),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  const list = listedList(form)
  const links = within(list).getAllByRole('link')
  expect(
    links.map((l) => (l.textContent ?? '').trim()),
    'the read order, the unnamed listed model out',
  ).toEqual([LISTED2_NAME, LISTED_NAME])
  expect(links.map((l) => l.getAttribute('href'))).toEqual([
    `#/profiles/instance/${PROFILE}/models/${LISTED2}`,
    `#/profiles/instance/${PROFILE}/models/${LISTED}`,
  ])
  for (const id of [LISTED, LISTED2, LISTED_UNNAMED]) {
    expect(list.textContent, `no ${id} in the list`).not.toContain(id)
    expect(lead(form).textContent, `no ${id} in the lead`).not.toContain(id)
  }
  expect(
    within(list).queryByText(en('name-unread')),
    'the unnamed model shows no name-unread row here',
  ).toBeNull()
  const select = modelSelect(form)
  expect(
    [...select.options].map((o) => o.value),
    'the select is unchanged: the choose option, then U',
  ).toEqual(['', UNLISTED])
})

// ── 82.3: the empty-left case ───────────────────────────────────────────

test('82.3: with every pool model listed the add-none text and the Models link stay as today, no select, the + stays, and the flag, the lead and the ul follow them', async () => {
  const { main } = await loaded({ modelProfiles: [poolRow(LISTED)] })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  expect(
    within(form).queryByRole('combobox'),
    'nothing left: no select',
  ).toBeNull()
  const none = within(form).getByText(en('instance-profile-models-add-none'))
  const modelsLink = within(form).getByRole('link', {
    name: en('nav-model-profiles'),
  })
  expect(
    modelsLink.getAttribute('href'),
    'the Models link points at the pool page',
  ).toBe('#/profiles/model')
  const flag = hideFlag(form)
  const leadP = lead(form)
  const list = listedList(form)
  expect(before(none, flag), 'the flag follows the add-none text').toBe(true)
  expect(before(modelsLink, flag), 'and the Models link, both as today').toBe(
    true,
  )
  expect(before(flag, leadP), 'the lead follows the flag').toBe(true)
  expect(before(leadP, list), 'the ul follows the lead').toBe(true)
  // Ruling (a): the add-none state has no action to take, so the form holds no
  // .save-actions row and no Add or Cancel button, and the ul ends the form.
  expect(
    form.querySelector('.save-actions'),
    'add-none: the form holds no .save-actions row',
  ).toBeNull()
  expect(
    within(form).queryByRole('button', {
      name: en('instance-profile-models-add-button'),
    }),
    'add-none: no Add button',
  ).toBeNull()
  expect(
    within(form).queryByRole('button', { name: en('confirm-cancel') }),
    'add-none: no Cancel button',
  ).toBeNull()
  expect(form.lastElementChild, 'add-none: the ul is last in the form').toBe(
    list,
  )
  const items = within(list).getAllByRole('listitem')
  expect(items, 'one row for the listed model').toHaveLength(1)
  const link = within(items[0]!).getByRole('link', { name: LISTED_NAME })
  expect(link.getAttribute('href')).toBe(
    `#/profiles/instance/${PROFILE}/models/${LISTED}`,
  )
  expect(
    within(s).getByRole('button', { name: en('instance-profile-models-add') }),
    'the + stays (26.8)',
  ).toBeTruthy()
})

// ── 82.4: the pool unread ───────────────────────────────────────────────

test('82.4: pool loading shows the LoadingText only, and a failed pool the failure text with its Sign in button as today: in neither the block nor the flag renders', async () => {
  const gate = deferred()
  const first = await loaded({ modelProfiles: () => gate.promise })
  const form = await openAdd(await modelsSection(first.main))
  await within(form).findByText(en('instance-models-loading'))
  expect(within(form).queryByRole('checkbox'), 'loading: no flag').toBeNull()
  expect(within(form).queryByRole('list'), 'loading: no list').toBeNull()
  expect(
    within(form).queryByText(en('instance-profile-models-already')),
    'loading: no lead',
  ).toBeNull()
  gate.resolve(reply(200, []))
  cleanup()
  const second = await loaded({
    modelProfiles: () => reply(401, { key: 'session-required', args: [] }),
  })
  const form2 = await openAdd(await modelsSection(second.main))
  await within(form2).findByText(en('session-ended-retry'))
  expect(
    within(form2).getByRole('button', { name: en('session-sign-in') }),
    'the failure keeps its Sign in button',
  ).toBeTruthy()
  expect(within(form2).queryByRole('checkbox'), 'failed: no flag').toBeNull()
  expect(within(form2).queryByRole('list'), 'failed: no list').toBeNull()
  expect(
    within(form2).queryByText(en('instance-profile-models-already')),
    'failed: no lead',
  ).toBeNull()
})

// ── 82.5: the unnamed drop ──────────────────────────────────────────────

test('82.5: an unlisted unnamed model stays out of the select with the names-failed logic unchanged, a listed unnamed model stays out of the ul, and while the names read is unread the block and the flag render nothing', async () => {
  // (a) The unlisted unnamed: nothing left to offer, the names-failed line
  // stands (pickerUnread), and the block names the listed one below it.
  const a = await loaded({
    modelProfiles: [poolRow(LISTED), poolRow(UNNAMED)],
  })
  const formA = await openAdd(await modelsSection(a.main))
  expect(
    within(formA).queryByRole('combobox'),
    'the unnamed model is not offered',
  ).toBeNull()
  expect(
    within(formA).getByRole('button', { name: en('read-again') }),
    'pickerUnread stands: the names-failed line is up',
  ).toBeTruthy()
  expect(
    within(formA).getByText(en('names-failed')),
    'with its words',
  ).toBeTruthy()
  expect(
    hideFlag(formA),
    'the named listed model still shows the flag',
  ).toBeTruthy()
  const listA = listedList(formA)
  expect(within(listA).getAllByRole('listitem')).toHaveLength(1)
  expect(
    within(listA).getByRole('link', { name: LISTED_NAME }),
    'naming the listed one',
  ).toBeTruthy()
  cleanup()
  // (b) A listed unnamed model stays out of the ul: the select offers the
  // unlisted named one, the list holds the named listed one alone.
  const b = await loaded({
    modelProfiles: [
      poolRow(LISTED),
      poolRow(LISTED_UNNAMED),
      poolRow(UNLISTED),
    ],
    instanceProfile: () =>
      reply(
        200,
        doc({
          models: [
            { id: LISTED, keys: 0 },
            { id: LISTED_UNNAMED, keys: 0 },
          ],
        }),
      ),
  })
  const formB = await openAdd(await modelsSection(b.main))
  await within(formB).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  expect(
    [...modelSelect(formB).options].map((o) => o.value),
    'the select offers the unlisted named model alone',
  ).toEqual(['', UNLISTED])
  const listB = listedList(formB)
  expect(within(listB).getAllByRole('listitem')).toHaveLength(1)
  expect(
    within(listB).queryByRole('link', { name: en('name-unread') }),
    'the unnamed listed model has no row',
  ).toBeNull()
  expect(listB.textContent, 'its id is nowhere in the block').not.toContain(
    LISTED_UNNAMED,
  )
  cleanup()
  // (c) While the names read is unread, the block and the flag render nothing.
  const gate = deferred()
  const c = await loaded({ profileNames: () => gate.promise })
  const formC = await openAdd(await modelsSection(c.main))
  expect(within(formC).queryByRole('checkbox'), 'no flag').toBeNull()
  expect(within(formC).queryByRole('list'), 'no list').toBeNull()
  expect(
    within(formC).queryByText(en('instance-profile-models-already')),
    'no lead',
  ).toBeNull()
  gate.resolve(reply(200, NAMES))
  await flushTasks()
})

// ── 82.6: the flag ──────────────────────────────────────────────────────

test('82.6: the flag is the Check reused, unchecked on every opening, and enabled while an add runs (it sends nothing)', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  const flag = hideFlag(form)
  expect(flag.getAttribute('type'), 'a native checkbox').toBe('checkbox')
  expect(flag.id, 'the field id and -add-hide').toBe(
    `${fieldIdOf(form)}-add-hide`,
  )
  expect(flag.checked, 'unchecked on the first opening').toBe(false)
  const label = flag.closest('label')
  expect(
    label?.classList.contains('check'),
    'the Check reused: a label.check',
  ).toBe(true)
  expect(label?.textContent?.trim(), 'its visible text is the label name').toBe(
    en('instance-profile-models-add-hide'),
  )
  // D2: the label sits in a classless div, a direct child of the form, so the
  // inline-flex flag is on its own line in every branch.
  expect(
    [
      label?.parentElement?.tagName,
      label?.parentElement?.className,
      label?.parentElement?.parentElement === form,
    ],
    'D2: the flag sits in a classless div, a direct child of the form',
  ).toEqual(['DIV', '', true])
  // Unchecked again at the next opening (resetAdd, no persistence).
  press(flag)
  expect(flag.checked, 'a press checks it').toBe(true)
  press(cancelVerb(form))
  await flushTasks()
  const form2 = await openAdd(s)
  expect(hideFlag(form2).checked, 'resetAdd puts it back unchecked').toBe(false)
  // Enabled while an add runs: the flag sends nothing, so the add never waits
  // on it and it never disables.
  cleanup()
  const gate = deferred()
  const third = await loaded({
    instanceProfileModelAdd: () => gate.promise,
  })
  const form3 = await openAdd(await modelsSection(third.main))
  await within(form3).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  choose(modelSelect(form3), UNLISTED)
  press(addVerb(form3))
  await waitFor(() => expect(sentAdd(third.bff)).toHaveLength(1))
  expect(
    addVerb(form3).getAttribute('aria-disabled'),
    'the add is in flight',
  ).toBe('true')
  const flag3 = hideFlag(form3)
  expect(flag3.disabled, 'the flag stays enabled while the add runs').toBe(
    false,
  )
  expect(
    flag3.getAttribute('aria-disabled'),
    'and is not aria-disabled',
  ).toBeNull()
  gate.resolve(reply(201, { running: [], notConverged: [] }))
  await flushTasks(8)
})

// ── 82.7: the flag hides and shows ──────────────────────────────────────

test('82.7: checked drops the lead and the ul from the DOM in all three branches and unchecked brings them back in the same place, with no focus move on either switch and no read or write sent', async () => {
  const branches: [string, BffOptions][] = [
    ['the select branch', {}],
    ['the empty-left branch', { modelProfiles: [poolRow(LISTED)] }],
    [
      'the unnamedLeft branch',
      { modelProfiles: [poolRow(LISTED), poolRow(UNNAMED)] },
    ],
  ]
  for (const [label, options] of branches) {
    const { bff, main } = await loaded(options)
    const s = await modelsSection(main)
    const form = await openAdd(s)
    await flushTasks(4)
    await quiet(bff)
    const flag = hideFlag(form)
    // D2: the Check sits in a bare div, so the lead-in is the wrapper's
    // previous sibling: the .field div, the Models-link paragraph, or the
    // names-failed line, in the three branches.
    const wrapper = flag.closest('label')?.parentElement ?? null
    const anchor = wrapper?.previousElementSibling ?? null
    expect(anchor, `${label}: the flag has its lead-in`).not.toBeNull()
    const n = bff.calls.length
    press(flag)
    expect(flag.checked, `${label}: checked`).toBe(true)
    expect(document.activeElement, `${label}: checking moves no focus`).toBe(
      flag,
    )
    expect(
      within(form).queryByText(en('instance-profile-models-already')),
      `${label}: the lead is gone`,
    ).toBeNull()
    expect(
      within(form).queryByRole('list'),
      `${label}: the list is gone`,
    ).toBeNull()
    expect(hideFlag(form), `${label}: the flag stays`).toBeTruthy()
    press(flag)
    expect(flag.checked, `${label}: unchecked again`).toBe(false)
    expect(document.activeElement, `${label}: unchecking moves no focus`).toBe(
      flag,
    )
    const lead2 = lead(form)
    const list2 = listedList(form)
    expect(
      before(flag, lead2),
      `${label}: the block returns after the flag`,
    ).toBe(true)
    expect(before(lead2, list2), `${label}: the lead precedes the list`).toBe(
      true,
    )
    expect(before(anchor!, flag), `${label}: the flag keeps its place`).toBe(
      true,
    )
    await quiet(bff)
    expect(
      bff.calls.length,
      `${label}: no read or write on either switch`,
    ).toBe(n)
    cleanup()
  }
})

// ── 82.8: no new reads, no focus, no sign-in surface ────────────────────

test('82.8: opening the form sends the copy-sources read of 81.2 and nothing more, the block and the flag render from the state already in, opening moves no focus beyond the + press, and the form carries no Sign in of its own', async () => {
  const { bff, main } = await loaded()
  const s = await modelsSection(main)
  const plus = within(s).getByRole('button', {
    name: en('instance-profile-models-add'),
  })
  const n = bff.calls.length
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  await quiet(bff)
  expect(
    bff.calls.slice(n).map((c) => `${c.method} ${c.path}`),
    'the opening sends the copy-sources read alone',
  ).toEqual([`GET ${POOL_READ}`])
  expect(
    document.activeElement,
    'opening moves no focus beyond the + press',
  ).toBe(plus)
  expect(
    within(form).queryByRole('button', { name: en('session-sign-in') }),
    'no Sign in control of their own',
  ).toBeNull()
  expect(hideFlag(form), 'the flag is in, from the existing state').toBeTruthy()
  expect(
    within(listedList(form)).getAllByRole('listitem'),
    'and so is the block',
  ).toHaveLength(1)
})

// ── 82.9: strings ───────────────────────────────────────────────────────

test('82.9: en_US.json holds the two keys of section 3 with the brief English and no em-dash, and the test mirror copies them', () => {
  const table: Record<string, string> = strings
  const brief: Record<string, string> = {
    'instance-profile-models-already':
      'Open a listed model to change its settings:',
    'instance-profile-models-add-hide': 'Hide listed model profiles',
  }
  for (const [key, english] of Object.entries(brief)) {
    expect(table[key], `${key} holds the brief English`).toBe(english)
    expect(table[key], `${key} has no em-dash`).not.toContain('\u2014')
    expect(EN[key], `${key} is copied into the test mirror`).toBe(english)
  }
  // "No added key is unused" is the coder's scope: every key above is read by
  // the form in the tests above, and `1a strings` in App.test.tsx pins the
  // mirror against the file.
})

// ── 82.10: accessibility (the jsdom-visible parts) ──────────────────────

test('82.10: the lead precedes the ul, the list is a list with its item count, each link is named by its visible model name, the tab order is the select, the flag, the links, the radios, Add, Cancel, and the flag is a native checkbox while the links are anchors', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  const leadP = lead(form)
  const list = listedList(form)
  expect(before(leadP, list), 'the lead precedes the list').toBe(true)
  const items = within(list).getAllByRole('listitem')
  expect(items, 'the list is announced with its items').toHaveLength(1)
  const link = within(list).getByRole('link', { name: LISTED_NAME })
  expect(
    link.getAttribute('href'),
    'an anchor with an href: keyboard-operable',
  ).toBeTruthy()
  const flag = hideFlag(form)
  expect(
    flag.getAttribute('type'),
    'native: the browser toggles it with Space',
  ).toBe('checkbox')
  // The tab order: select, flag, links, radios, Add, Cancel.
  const select = modelSelect(form)
  const set = fieldset(form)
  const actions = saveActions(form)
  expect(before(select, flag), 'the select is before the flag').toBe(true)
  expect(before(flag, link), 'the flag is before the links').toBe(true)
  expect(before(link, set), 'the links are before the radios').toBe(true)
  expect(before(set, actions), 'the radios are before the buttons').toBe(true)
  expect(
    before(
      within(actions).getByRole('button', {
        name: en('instance-profile-models-add-button'),
      }),
      within(actions).getByRole('button', { name: en('confirm-cancel') }),
    ),
    'Add is before Cancel',
  ).toBe(true)
})
