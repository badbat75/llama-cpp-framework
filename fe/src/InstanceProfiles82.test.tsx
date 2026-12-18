// Brief 83 (slice S22, fe/briefs/83-hide-flag-gone.md): the add form is back
// to before S20a: the hide flag and the listed-models block are gone, and the
// select offers every named model profile of the node in the pool's order, the
// ones the profile lists included (the user's 2026-12-15 ruling). One test per
// criterion 83.1, 83.2 and the add form's part of 83.8; the test name cites the
// criterion. The fixture is the worked example of the brief: the profile
// 8af019de lists 1ffa699d (Qwen4-35B-A3B-Q8_0), the pool offers it and the
// unlisted named models beside it, and a copy pair (81's shape) so the form
// holds its radios too. The flag's and the block's words leave the strings file
// with the slice, so the absence pins read the literals, never `en` of a
// retired key, and the flag is asked for by its id suffix, never by name.
//
// What jsdom cannot see is left to the designer's `fe/ux` run: the reflow of
// 83.8 (320 px, 200 % text).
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
import strings from './strings/en_US.json'
import {
  deferred,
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

/** The worked example: the profile lists 1ffa699d, Qwen4-35B-A3B-Q8_0. */
const LISTED = '1ffa699d'
const LISTED_NAME = 'Qwen4-35B-A3B-Q8_0'
/** A second listed model, for the select's pool-order pin of 83.2. */
const LISTED2 = '3c8d52be'
const LISTED2_NAME = 'Mistral-Nemo-12B'
/** The unlisted named model the select offers. */
const UNLISTED = '2f6a90c4'
const UNLISTED_NAME = 'Gemma3-4B'
/** An unlisted model the names store does not name (28 V2b.3). */
const UNNAMED = '5b0a73d9'

/** The flag's and the block's words as they were (83.1, 83.2): the keys leave
 *  the strings file with the slice, so the absence pins read the literals. */
const HIDE_WORDS = 'Hide listed model profiles'
const LEAD_WORDS = 'Open a listed model to change its settings:'

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

/** The names store: the server the profile runs, the models above except the
 *  unnamed, and the copy pair's profile and model (81's shape). */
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
 *  extra rows (83.2) name their own pool. */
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

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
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

/** The English of a key the EN mirror does not carry, read from
 *  strings/en_US.json: the page shows what the file says. */
function words(key: string): string {
  return (strings as Record<string, string>)[key] ?? `[${key}]`
}

/** The open form's three branches (83.1, 83.2): the label, the fixture, the
 *  branch's marker (its positive control, so the absence pins below are not
 *  vacuous), and the branch's shape once the block is gone. The add-none and
 *  names-failed fixtures list LISTED, so today's block stands in all three. */
const BRANCHES: [
  string,
  BffOptions,
  (form: HTMLElement) => void,
  (form: HTMLElement) => Promise<void>,
][] = [
  [
    'the select branch',
    {},
    (form) => {
      modelSelect(form)
    },
    async (form) => {
      const field = modelSelect(form).closest('.field')
      expect(field, 'the select sits in a .field').not.toBeNull()
      const set = await within(form).findByRole('group', {
        name: en('model-profile-start-from'),
      })
      expect(
        field!.nextElementSibling,
        'the field is followed by the fieldset: no block between',
      ).toBe(set)
    },
  ],
  [
    'the add-none branch',
    { modelProfiles: [] },
    (form) => {
      within(form).getByText(en('instance-profile-models-add-none'))
      within(form).getByRole('link', { name: en('nav-model-profiles') })
    },
    async (form) => {
      const linkPara = within(form)
        .getByRole('link', { name: en('nav-model-profiles') })
        .closest('p')
      const row = form.querySelector('.save-actions')
      expect(
        form.lastElementChild,
        'the .save-actions row ends the form (112 SA112.1)',
      ).toBe(row)
      expect(row, 'add-none: a .save-actions row').not.toBeNull()
      expect(
        row!.previousElementSibling,
        'the link paragraph is the row previous sibling',
      ).toBe(linkPara)
      // Ruling (a) of 82.3 is superseded by 112 SA112.1.
      expect(
        Array.from(row!.querySelectorAll('button')).map((b) => b.textContent),
        'add-none: the row holds exactly one button, Cancel',
      ).toEqual([en('confirm-cancel')])
      expect(
        within(form).queryByRole('button', {
          name: en('instance-profile-models-add-button'),
        }),
        'add-none: no Add button',
      ).toBeNull()
    },
  ],
  [
    'the names-failed branch',
    { modelProfiles: [poolRow(UNNAMED)] },
    (form) => {
      within(form).getByText(en('names-failed'))
      within(form).getByRole('button', { name: en('read-again') })
    },
    async (form) => {
      const row = form.querySelector('.save-actions')
      expect(
        form.lastElementChild,
        'the .save-actions row ends the form (112 SA112.1)',
      ).toBe(row)
      expect(row, 'names-failed: a .save-actions row').not.toBeNull()
      const readAgain = within(form).getByRole('button', {
        name: en('read-again'),
      })
      const inRow = Array.from(row!.querySelectorAll('button'))
      expect(inRow[0], 'Read again is the first button in the row').toBe(
        readAgain,
      )
      expect(inRow[1]?.textContent, 'Cancel is the second').toBe(
        en('confirm-cancel'),
      )
      expect(inRow).toHaveLength(2)
    },
  ],
]

// ── 83.1: the flag is gone ──────────────────────────────────────────────

test('83.1: in every branch of the open form (the select, add-none, names-failed) no element carries the id ending -add-hide and no text "Hide listed model profiles" renders', async () => {
  for (const [label, options, marker] of BRANCHES) {
    const { main } = await loaded(options)
    const form = await openAdd(await modelsSection(main))
    marker(form)
    expect(
      form.querySelector('[id$="-add-hide"]'),
      `${label}: no element carries the flag id`,
    ).toBeNull()
    expect(
      within(form).queryByText(HIDE_WORDS),
      `${label}: the flag's words render nowhere`,
    ).toBeNull()
    cleanup()
  }
})

test('83.1: the pool loading shows the LoadingText only and the failed pool the failure with its Sign in, as today, with no flag and no block', async () => {
  const gate = deferred()
  const first = await loaded({ modelProfiles: () => gate.promise })
  const form = await openAdd(await modelsSection(first.main))
  await within(form).findByText(en('instance-models-loading'))
  expect(form.querySelector('[id$="-add-hide"]'), 'loading: no flag').toBeNull()
  expect(within(form).queryByText(LEAD_WORDS), 'loading: no lead').toBeNull()
  expect(form.querySelector('ul'), 'loading: no ul').toBeNull()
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
  expect(form2.querySelector('[id$="-add-hide"]'), 'failed: no flag').toBeNull()
  expect(within(form2).queryByText(LEAD_WORDS), 'failed: no lead').toBeNull()
  expect(form2.querySelector('ul'), 'failed: no ul').toBeNull()
})

test("83.1: opening the form sends nothing (88.10: the copy lists this profile's rows), moves no focus beyond the + press, carries no Sign in of its own, and holds no flag", async () => {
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
    'the opening sends no read',
  ).toEqual([])
  expect(
    document.activeElement,
    'opening moves no focus beyond the + press',
  ).toBe(plus)
  expect(
    within(form).queryByRole('button', { name: en('session-sign-in') }),
    'no Sign in control of their own',
  ).toBeNull()
  expect(
    form.querySelector('[id$="-add-hide"]'),
    'the flag is gone from the state already in',
  ).toBeNull()
})

// ── 83.2: the select offers every named model, the block is gone ────────

test("83.2: the select lists every named model profile of the pool in the pool's order, the listed one included and the unnamed out: the choose option first, the name as text, the id as value", async () => {
  const { main } = await loaded({
    modelProfiles: [
      poolRow(UNLISTED),
      poolRow(LISTED),
      poolRow(UNNAMED),
      poolRow(LISTED2),
    ],
  })
  const form = await openAdd(await modelsSection(main))
  const select = modelSelect(form)
  expect(
    [...select.options].map((o) => o.value),
    "the pool's order, the listed included, the unnamed out",
  ).toEqual(['', UNLISTED, LISTED, LISTED2])
  expect(
    [...select.options].map((o) => (o.textContent ?? '').trim()),
    'the choose words, then the names, none marked (88.2)',
  ).toEqual([
    words('instance-profile-models-add-choose'),
    UNLISTED_NAME,
    LISTED_NAME,
    LISTED2_NAME,
  ])
})

test("83.2: the block is gone in every branch: no lead text, no ul of entry links and no bare div around them, and each branch keeps today's shape", async () => {
  for (const [label, options, marker, shape] of BRANCHES) {
    const { main } = await loaded(options)
    const form = await openAdd(await modelsSection(main))
    marker(form)
    expect(within(form).queryByText(LEAD_WORDS), `${label}: no lead`).toBeNull()
    expect(form.querySelector('ul'), `${label}: no ul`).toBeNull()
    await shape(form)
    cleanup()
  }
})

test('83.2: a profile that lists every named model still shows the choice: the select offers the listed model, and the radios, CopyField and the buttons stand (left.length > 0)', async () => {
  const { main } = await loaded({ modelProfiles: [poolRow(LISTED)] })
  const form = await openAdd(await modelsSection(main))
  const select = modelSelect(form)
  expect(
    [...select.options].map((o) => o.value),
    'the listed model is offered',
  ).toEqual(['', LISTED])
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  expect(copySelectIn(form), 'CopyField stands').not.toBeNull()
  const actions = saveActions(form)
  expect(
    within(actions).getByRole('button', {
      name: en('instance-profile-models-add-button'),
    }),
    'Add stands',
  ).toBeTruthy()
  expect(
    within(actions).getByRole('button', { name: en('confirm-cancel') }),
    'Cancel stands',
  ).toBeTruthy()
})

// ── 83.8: the tab order (the jsdom-visible part) ────────────────────────

test("83.8: the add form's tab order is the select, the radios, Add, Cancel: the flag's stop and the block's links are gone, and the hidden CopyField is no stop", async () => {
  const { main } = await loaded()
  const form = await openAdd(await modelsSection(main))
  await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  const stops = [...form.querySelectorAll('a, button, input, select')]
    .filter((el) => el.closest('[hidden]') === null)
    .map((el) =>
      el instanceof HTMLSelectElement
        ? 'select'
        : el instanceof HTMLInputElement
          ? el.type
          : el.tagName === 'A'
            ? 'a'
            : 'button',
    )
  expect(stops, 'the select, the two radios, Add, Cancel').toEqual([
    'select',
    'radio',
    'radio',
    'button',
    'button',
  ])
  // With a model chosen the name field is a stop, between the select and the
  // radios (88.2, 88.28).
  fireEvent.change(modelSelect(form), { target: { value: LISTED } })
  const withName = [...form.querySelectorAll('a, button, input, select')]
    .filter((el) => el.closest('[hidden]') === null)
    .map((el) =>
      el instanceof HTMLSelectElement
        ? 'select'
        : el instanceof HTMLInputElement
          ? el.type
          : el.tagName === 'A'
            ? 'a'
            : 'button',
    )
  expect(withName, 'the select, the name, the radios, Add, Cancel').toEqual([
    'select',
    'text',
    'radio',
    'radio',
    'button',
    'button',
  ])
})
