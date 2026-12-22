// Brief 121 (fe/briefs/121-one-model-profile.md) NB8b, criteria MP121.6 to
// MP121.11: the model profile page reads and saves ONE document for every
// engine (`GET` and `PUT /api/profiles/model/<id>/document`, api-contract.md
// "NB7"), draws it as parts (Every engine, llama.cpp, Strata), and answers the
// partial writes the save can leave. The user's clarification of 2026-12-22
// (PLAN.md step 32): a profile that only Strata can serve (a `.strata` file)
// has no llama.cpp part, sends no llama.cpp form and offers no way to add one;
// the llama.cpp-only profile is its mirror. NB8c (the Engines row, Add to
// Strata, Remove from <engine>) is not here: today's Prepare for Strata keeps
// working until it lands. Names: `121 MP121.n:`. Geometry (the part headings'
// alignment, 320 px) is the UX check's (fe/ux/check.js, `model-profile-*`).
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  DOCUMENT_ID,
  ENGINES_TWO,
  MODEL_ORIGIN,
  deferred,
  accName,
  before,
  en,
  fakeBff,
  llamaForm,
  profileDocument,
  quiet,
  reply,
  startAt,
  stubDialog,
  strataForm,
  type BffOptions,
} from './test/bff.ts'

const ID = DOCUMENT_ID
const HASH = `#/profiles/model/${ID}`
const DOC_PATH = `/api/profiles/model/${ID}/document`
const OLD_PATH = `/api/profiles/model/${ID}`
const NAMES = { server: {}, instance: {}, model: { [ID]: 'Swift-Qwen4' } }

/** The strings the brief's section 6 gives, as literals: the strings file is
 * the coder's, and `en()` reads the harness mirror of it. */
const SHARED = 'Every engine'
const LLAMA = 'llama.cpp'
const STRATA = 'Strata'
const SAMPLING = 'Sampling and reasoning'
const ROWS = [
  'Temperature',
  'Top-k',
  'Top-p',
  'Min-p',
  'Presence penalty',
  'Repetition penalty',
  'Reasoning effort',
] as const

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
  startAt(HASH)
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
  localStorage.clear()
  vi.restoreAllMocks()
  document.documentElement.style.removeProperty('--space-3')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Bff = ReturnType<typeof fakeBff>
type Doc = ReturnType<typeof profileDocument>

/** GET answers in order, the last repeated: the n-th read gets the n-th. */
function docs(...answers: Doc[]) {
  return (_id: string, n: number) =>
    reply(200, answers[Math.min(n, answers.length) - 1])
}

/** The page of the document, the node of `options.engines` (two by default),
 * its h1 and Tags card drawn and the read settled. */
async function open(
  doc: Doc = profileDocument(),
  options: BffOptions = {},
): Promise<{ bff: Bff; main: HTMLElement }> {
  const bff = fakeBff({
    engines: ENGINES_TWO,
    profileNames: NAMES,
    modelDocument: docs(doc),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 }, { timeout: 1500 })
  await within(main).findByRole(
    'heading',
    { name: en('model-profile-tags') },
    { timeout: 1500 },
  )
  await quiet(bff)
  return { bff, main }
}

/** Opens every folded card (a card's toggle sits in its h3). */
function openCards(main: HTMLElement) {
  for (const b of main.querySelectorAll<HTMLElement>(
    'h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(b)
}

/** A part: the `section` its h2 names (`aria-labelledby`). */
function part(main: HTMLElement, name: string): HTMLElement {
  return within(main).getByRole('region', { name })
}

function hasPart(main: HTMLElement, name: string): boolean {
  return within(main).queryByRole('region', { name }) !== null
}

/** The h2 names of the page, in order. */
function h2s(main: HTMLElement): string[] {
  return within(main)
    .queryAllByRole('heading', { level: 2 })
    .map((h) => (h.textContent ?? '').trim())
}

/** A row's fieldset (a DefaultBox row), named by its label. */
function row(scope: HTMLElement, label: string): HTMLElement {
  return within(scope).getByRole('group', { name: label })
}

function boxOf(scope: HTMLElement, label: string): HTMLInputElement {
  return within(row(scope, label)).getByRole('checkbox', {
    name: en('option-default'),
  }) as HTMLInputElement
}

function inputOf(scope: HTMLElement, label: string): HTMLInputElement {
  return within(row(scope, label)).getByRole('textbox', {
    name: label,
  }) as HTMLInputElement
}

function typeIn(el: HTMLElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

const TEMPERATURE = 'Temperature'
const CTX = en('model-profile-max-output')
const NATIVE = en('strata-model-native')

/** The real bodies of the document saves. */
function saves(bff: Bff) {
  return bff.documents.filter((c) => c.method === 'PUT').map((c) => c.body)
}

function reads(bff: Bff) {
  return bff.documents.filter((c) => c.method === 'GET')
}

/** A refusal under a control: aria-invalid and a linked error with `text`. */
function errorUnder(el: HTMLElement, text: string) {
  expect(el.getAttribute('aria-invalid'), 'aria-invalid').toBe('true')
  const error = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id))
    .find((e) => e !== null && e.textContent === text)
  expect(error, `the error ${text} is linked`).toBeDefined()
}

// ── MP121.6: the read and the parts ─────────────────────────────────────

test('121 MP121.6: the page reads the document route once and never the per-engine one', async () => {
  const { bff } = await open()
  expect(reads(bff).map((c) => c.path)).toEqual([DOC_PATH])
  expect(
    bff.calls.filter((c) => c.path === OLD_PATH && c.via === undefined),
    'the per-engine document is not asked',
  ).toEqual([])
})

test('121 MP121.6: a profile on both engines draws Every engine, llama.cpp, Strata in that order, each part a section named by its h2', async () => {
  const { main } = await open()
  expect(h2s(main).filter((n) => [SHARED, LLAMA, STRATA].includes(n))).toEqual([
    SHARED,
    LLAMA,
    STRATA,
  ])
  for (const name of [SHARED, LLAMA, STRATA])
    expect(hasPart(main, name), `section ${name}`).toBe(true)
  expect(
    before(
      within(main).getByRole('heading', {
        name: en('model-profiles-column-used-by'),
      }),
      within(main).getByRole('heading', { level: 2, name: SHARED }),
    ),
    'Used by comes before the parts',
  ).toBe(true)
})

test('121 MP121.6: each card sits in its part: Tags and Sampling in Every engine, the llama.cpp cards in llama.cpp, Model files in Strata', async () => {
  const { main } = await open()
  const shared = part(main, SHARED)
  expect(
    within(shared).getByRole('heading', { name: en('model-profile-tags') }),
  ).toBeTruthy()
  expect(within(shared).getByRole('heading', { name: SAMPLING })).toBeTruthy()
  expect(
    within(part(main, LLAMA)).getByRole('heading', {
      name: en('model-profile-advanced'),
    }),
  ).toBeTruthy()
  expect(
    within(part(main, STRATA)).getByRole('heading', {
      name: en('strata-model-files'),
    }),
  ).toBeTruthy()
  expect(
    within(part(main, LLAMA)).queryByRole('heading', {
      name: en('model-profile-tags'),
    }),
    'Tags is not repeated in a form',
  ).toBeNull()
})

test('121 MP121.6: Every engine carries its intro', async () => {
  const { main } = await open()
  expect(
    within(part(main, SHARED)).getByText(en('model-profile-part-shared-intro')),
  ).toBeTruthy()
})

test('121 MP121.6: with part headings drawn, the summary line and the hidden h2 "Model profile settings" are gone', async () => {
  const { main } = await open()
  expect(main.querySelector('.model-profile-summary')).toBeNull()
  expect(h2s(main)).not.toContain(en('model-profile-settings-title'))
})

test('121 MP121.6 (D2): a llama.cpp-only profile on a node with one engine draws no part heading, and Sampling and reasoning is the card after Tags', async () => {
  const { main } = await open(
    profileDocument({ forms: { 'llama.cpp': llamaForm(), strata: null } }),
    { engines: undefined },
  )
  for (const name of [SHARED, LLAMA, STRATA])
    expect(h2s(main), `no h2 ${name}`).not.toContain(name)
  const order = [
    en('model-profile-tags'),
    SAMPLING,
    en('model-profile-assets'),
    en('model-profile-embeddings'),
  ].map((name) => within(main).getByRole('heading', { name }))
  for (let i = 1; i < order.length; i++)
    expect(before(order[i - 1]!, order[i]!), `card ${i} follows ${i - 1}`).toBe(
      true,
    )
})

test('121 MP121.6 (D2): a llama.cpp-only profile on a node with two engines draws Every engine and llama.cpp, and no Strata part', async () => {
  const { main } = await open(
    profileDocument({ forms: { 'llama.cpp': llamaForm(), strata: null } }),
  )
  expect(h2s(main).filter((n) => [SHARED, LLAMA, STRATA].includes(n))).toEqual([
    SHARED,
    LLAMA,
  ])
})

// ── MP121.7: Every engine ───────────────────────────────────────────────

test('121 MP121.7: the Sampling and reasoning card is open on a first arrival, once on the page, and holds the seven rows in order', async () => {
  const { main } = await open()
  const shared = part(main, SHARED)
  const toggle = within(shared).getByRole('button', { name: SAMPLING })
  expect(toggle.getAttribute('aria-expanded'), 'open by default').toBe('true')
  expect(
    within(main).getAllByRole('heading', { name: SAMPLING }),
    'one card',
  ).toHaveLength(1)
  const names = within(toggle.closest('section')!)
    .getAllByRole('group')
    .map((g) => accName(g))
    .filter((n) => (ROWS as readonly string[]).includes(n))
  expect(names).toEqual([...ROWS])
})

test('121 MP121.7: a key the document holds is shown unticked with its value, an absent one ticked with "each engine\'s default"', async () => {
  const { main } = await open(
    profileDocument({
      values: { temperature: '0.6', 'top-k': '20', 'reasoning-effort': 'low' },
    }),
  )
  const shared = part(main, SHARED)
  expect(boxOf(shared, 'Temperature').checked).toBe(false)
  expect(inputOf(shared, 'Temperature').value).toBe('0.6')
  expect(inputOf(shared, 'Top-k').value).toBe('20')
  for (const label of [
    'Top-p',
    'Min-p',
    'Presence penalty',
    'Repetition penalty',
  ]) {
    expect(boxOf(shared, label).checked, `${label} at its default`).toBe(true)
    expect(
      row(shared, label).textContent,
      `${label} says the default`,
    ).toContain(en('model-sampling-default'))
  }
})

test('121 MP121.7: Reasoning effort is a select of minimal to max, and a stored word outside them stays one more option showing the word', async () => {
  const { main } = await open(
    profileDocument({ values: { 'reasoning-effort': 'ultra-deep' } }),
  )
  const select = within(row(part(main, SHARED), 'Reasoning effort')).getByRole(
    'combobox',
    { name: 'Reasoning effort' },
  ) as HTMLSelectElement
  const texts = Array.from(select.options).map((o) => o.textContent)
  for (const level of ['minimal', 'low', 'medium', 'high', 'xhigh', 'max'])
    expect(texts, `the level ${level}`).toContain(level)
  expect(texts, 'the stored word is an option').toContain('ultra-deep')
  expect(select.options[select.selectedIndex]?.textContent).toBe('ultra-deep')
})

test('121 MP121.7: a refusal keyed to a neutral row (part model) is shown under that row with focus and aria-invalid, in no form', async () => {
  const { main } = await open(profileDocument(), {
    modelDocumentSave: () =>
      reply(422, {
        key: 'strata-sampling-out-of-range',
        args: ['temperature', '-1'],
        field: 'temperature',
        part: 'model',
        saved: [],
      }),
  })
  const shared = part(main, SHARED)
  typeIn(inputOf(shared, TEMPERATURE), '-1')
  fireEvent.click(saveButton(main))
  const input = inputOf(shared, TEMPERATURE)
  await waitFor(() =>
    errorUnder(
      input,
      en('api-strata-sampling-out-of-range', 'temperature', '-1'),
    ),
  )
  expect(document.activeElement, 'focus on the row').toBe(input)
  expect(
    within(part(main, LLAMA))
      .queryAllByRole('textbox', { name: /./ })
      .filter((e) => e.getAttribute('aria-invalid') === 'true'),
    'no invalid control in the llama.cpp part',
  ).toEqual([])
})

// ── MP121.8: the llama.cpp part ─────────────────────────────────────────

test('121 MP121.8: the llama.cpp part has no Sampling overrides card, no neutral row and no Reasoning effort row', async () => {
  const { main } = await open()
  openCards(main)
  const llama = part(main, LLAMA)
  expect(
    within(main).queryByRole('heading', {
      name: 'Sampling overrides',
    }),
    'no Sampling overrides anywhere',
  ).toBeNull()
  for (const label of ROWS)
    expect(
      within(llama).queryByRole('group', { name: label }),
      `no ${label} row in llama.cpp`,
    ).toBeNull()
  expect(
    within(part(main, SHARED)).getByRole('group', { name: 'Reasoning effort' }),
    'the one Reasoning effort row is in Every engine',
  ).toBeTruthy()
})

test('121 MP121.8: Backend sampling is the last row of Advanced, after Chat kwargs', async () => {
  const { main } = await open()
  openCards(main)
  const advanced = within(part(main, LLAMA))
    .getByRole('heading', { name: en('model-profile-advanced') })
    .closest('section')!
  const rows = within(advanced).getAllByRole('group')
  const last = rows[rows.length - 1]!
  expect(
    within(advanced).getByRole('group', {
      name: en('model-profile-backend-sampling'),
    }),
    'Backend sampling is the last row',
  ).toBe(last)
  expect(
    before(
      within(advanced).getByRole('textbox', {
        name: en('model-profile-chat-kwargs'),
      }),
      last,
    ),
    'after Chat kwargs',
  ).toBe(true)
})

test('121 MP121.8: the jump rail lists the llama.cpp cards that remain and not Sampling overrides', async () => {
  const { main } = await open()
  const rail = within(main).getByRole('navigation', {
    name: en('model-profile-jump-label'),
  })
  const names = within(rail)
    .getAllByRole('button')
    .map((b) => b.textContent)
  expect(names).toContain(en('model-profile-advanced'))
  expect(names).not.toContain('Sampling overrides')
})

test('121 MP121.8: the Assets card reads the project URL from the llama.cpp form', async () => {
  const { main } = await open(
    profileDocument({
      forms: {
        'llama.cpp': llamaForm(
          {},
          {
            projectUrl: 'https://huggingface.co/org/swift',
            origin: MODEL_ORIGIN,
          },
        ),
        strata: strataForm(),
      },
    }),
  )
  const assets = document.getElementById('model-profile-assets-body')
  expect(assets, 'the Assets card').not.toBeNull()
  expect(assets!.textContent).toContain('https://huggingface.co/org/swift')
  expect(part(main, LLAMA).contains(assets)).toBe(true)
})

test('121 MP121.8: the Origin row stays in the page head after Used by, always visible, read from the llama.cpp form', async () => {
  const { main } = await open(
    profileDocument({
      forms: {
        'llama.cpp': llamaForm({}, { origin: MODEL_ORIGIN }),
        strata: strataForm(),
      },
    }),
  )
  const dt = [...main.querySelectorAll('dl.assets dt')].find(
    (el) => el.textContent?.trim() === en('model-profile-origin'),
  )
  expect(dt, 'the Origin row').toBeDefined()
  expect(dt!.nextElementSibling?.textContent).toContain(MODEL_ORIGIN.repo)
  expect(dt!.closest('section.card'), 'in no card').toBeNull()
  expect(dt!.closest('[hidden]'), 'never folded away').toBeNull()
  const usedBy = within(main).getByRole('heading', {
    name: en('model-profiles-column-used-by'),
  })
  expect(before(usedBy, dt!), 'after Used by').toBe(true)
  expect(
    before(
      dt!,
      within(main).getByRole('navigation', {
        name: en('model-profile-jump-label'),
      }),
    ),
    'in the head, before the jump rail',
  ).toBe(true)
})

// ── MP121.9: the Strata part ────────────────────────────────────────────

test('121 MP121.9: the Strata part draws Model files and Speculation, and no Sampling and reasoning card or neutral row', async () => {
  const { main } = await open()
  openCards(main)
  const strata = part(main, STRATA)
  for (const k of ['strata-model-files', 'strata-model-speculation'])
    expect(within(strata).getByRole('heading', { name: en(k) }), k).toBeTruthy()
  expect(within(strata).queryByRole('heading', { name: SAMPLING })).toBeNull()
  for (const label of ROWS)
    expect(
      within(strata).queryByRole('group', { name: label }),
      `no ${label} row in Strata`,
    ).toBeNull()
  expect(within(strata).getByRole('group', { name: NATIVE })).toBeTruthy()
})

test('121 MP121.9: an unavailable Strata shows one Notice and disables its fields inside its part, the other parts stay editable', async () => {
  const { main } = await open(
    profileDocument({
      forms: {
        'llama.cpp': llamaForm(),
        strata: strataForm({}, { available: false }),
      },
    }),
  )
  openCards(main)
  const text = en('model-profile-engine-unavailable', STRATA)
  expect(within(main).getAllByText(text), 'one Notice').toHaveLength(1)
  expect(within(part(main, STRATA)).getByText(text)).toBeTruthy()
  expect(inputOf(part(main, STRATA), NATIVE).disabled, 'Strata off').toBe(true)
  expect(inputOf(part(main, SHARED), TEMPERATURE).disabled, 'shared on').toBe(
    false,
  )
  expect(inputOf(part(main, LLAMA), CTX).disabled, 'llama.cpp on').toBe(false)
})

// ── MP121.10: the save ──────────────────────────────────────────────────

/** One save of `edit`, answered `answer`; the bodies sent. */
async function saveWith(
  edit: (main: HTMLElement) => void,
  doc: Doc = profileDocument(),
  options: BffOptions = {},
) {
  const { bff, main } = await open(doc, options)
  openCards(main)
  edit(main)
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(saves(bff).length).toBeGreaterThan(0))
  return { bff, main }
}

test('121 MP121.10: a changed shared key sends the revision and values alone, with no forms', async () => {
  const { bff } = await saveWith((main) =>
    typeIn(inputOf(part(main, SHARED), TEMPERATURE), '0.5'),
  )
  expect(saves(bff)).toEqual([
    { revision: 'doc-r1', values: { temperature: '0.5' } },
  ])
})

test('121 MP121.10: a changed llama.cpp key sends that form alone, with no values and no Strata form', async () => {
  const { bff } = await saveWith((main) =>
    typeIn(inputOf(part(main, LLAMA), CTX), '4096'),
  )
  expect(saves(bff)).toEqual([
    { revision: 'doc-r1', forms: { 'llama.cpp': { 'n-predict': '4096' } } },
  ])
})

test('121 MP121.10: a changed Strata key sends that form alone', async () => {
  const { bff } = await saveWith((main) =>
    typeIn(inputOf(part(main, STRATA), NATIVE), '/m/new.gguf'),
  )
  expect(saves(bff)).toEqual([
    { revision: 'doc-r1', forms: { strata: { native: '/m/new.gguf' } } },
  ])
})

test('121 MP121.10: a save of the shared and both forms sends each changed key under its part and nothing else', async () => {
  const { bff } = await saveWith((main) => {
    typeIn(inputOf(part(main, SHARED), TEMPERATURE), '0.5')
    typeIn(inputOf(part(main, LLAMA), CTX), '4096')
    typeIn(inputOf(part(main, STRATA), NATIVE), '/m/new.gguf')
  })
  expect(saves(bff)).toEqual([
    {
      revision: 'doc-r1',
      values: { temperature: '0.5' },
      forms: {
        'llama.cpp': { 'n-predict': '4096' },
        strata: { native: '/m/new.gguf' },
      },
    },
  ])
})

test('121 MP121.10: a row put back to its default is sent as null, in the shared part and in a form', async () => {
  const { bff } = await saveWith((main) => {
    fireEvent.click(boxOf(part(main, SHARED), TEMPERATURE))
    fireEvent.click(boxOf(part(main, LLAMA), CTX))
  })
  expect(saves(bff)).toEqual([
    {
      revision: 'doc-r1',
      values: { temperature: null },
      forms: { 'llama.cpp': { 'n-predict': null } },
    },
  ])
})

test('121 MP121.10: with nothing changed Save is off and sends nothing', async () => {
  const { bff, main } = await open()
  expect(reads(bff), 'the document was read').toHaveLength(1)
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(saveButton(main))
  await quiet(bff)
  expect(saves(bff)).toEqual([])
})

test('121 MP121.10: a 200 says Saved and its revision is the base of the next save', async () => {
  const { bff, main } = await saveWith(
    (m) => typeIn(inputOf(part(m, SHARED), TEMPERATURE), '0.5'),
    profileDocument(),
    {
      modelDocumentSave: () =>
        reply(200, { revision: 'doc-r5', running: [], notConverged: [] }),
    },
  )
  await within(main).findByText(en('save-saved'))
  typeIn(inputOf(part(main, SHARED), TEMPERATURE), '0.4')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(saves(bff)).toHaveLength(2))
  expect((saves(bff)[1] as { revision: string }).revision).toBe('doc-r5')
})

test('121 MP121.10: a 409 reads the document again and keeps the edit, an unedited key showing its fresh value', async () => {
  const fresh = profileDocument({
    revision: 'doc-r2',
    values: { temperature: '0.6', 'top-k': '64' },
  })
  const { bff, main } = await saveWith(
    (m) => typeIn(inputOf(part(m, SHARED), TEMPERATURE), '0.5'),
    profileDocument(),
    {
      modelDocument: docs(profileDocument(), fresh),
      modelDocumentSave: () =>
        reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
    },
  )
  await waitFor(() => expect(reads(bff)).toHaveLength(2))
  await waitFor(() =>
    expect(inputOf(part(main, SHARED), 'Top-k').value).toBe('64'),
  )
  expect(inputOf(part(main, SHARED), TEMPERATURE).value, 'the edit stays').toBe(
    '0.5',
  )
})

test.each([
  ['llama.cpp', 'ple'],
  ['strata', 'ple-gguf'],
] as const)(
  "a 422 for part %s names the key %s: the error is under that part's row and not under the other form's (121 MP121.10)",
  async (partName, field) => {
    const doc = profileDocument({
      forms: {
        'llama.cpp': llamaForm({ ple: 'a.gguf' }),
        strata: strataForm({ 'ple-gguf': 'b.bin' }),
      },
    })
    const { main } = await saveWith(
      (m) => typeIn(inputOf(part(m, SHARED), TEMPERATURE), '0.5'),
      doc,
      {
        modelDocumentSave: () =>
          reply(422, {
            key: 'comment-markers',
            args: [field],
            field,
            part: partName,
            saved: [],
          }),
      },
    )
    const llamaPle = within(part(main, LLAMA)).getByRole('textbox', {
      name: en('model-profile-ple'),
    })
    const strataPle = within(part(main, STRATA)).getByRole('textbox', {
      name: en('strata-model-ple'),
    })
    const [refused, other] =
      partName === 'llama.cpp' ? [llamaPle, strataPle] : [strataPle, llamaPle]
    await waitFor(() => errorUnder(refused, en('api-comment-markers', field)))
    expect(
      other.getAttribute('aria-invalid'),
      'the other form is clean',
    ).not.toBe('true')
  },
)

test('121 MP121.10: a 422 after a form was written reads the document again, keeps the edits on top, and the next save sends only what is not yet written', async () => {
  const written = profileDocument({
    revision: 'doc-r2',
    forms: {
      'llama.cpp': llamaForm({ 'n-predict': '4096' }),
      strata: strataForm(),
    },
  })
  const answers = [
    () =>
      reply(422, {
        key: 'comment-markers',
        args: ['native'],
        field: 'native',
        part: 'strata',
        saved: ['llama.cpp'],
      }),
    () => reply(200, { revision: 'doc-r3', running: [], notConverged: [] }),
  ]
  let n = 0
  const { bff, main } = await saveWith(
    (m) => {
      typeIn(inputOf(part(m, LLAMA), CTX), '4096')
      typeIn(inputOf(part(m, STRATA), NATIVE), '/m/new;gguf')
    },
    profileDocument(),
    {
      modelDocument: docs(profileDocument(), written),
      modelDocumentSave: () => answers[Math.min(n++, 1)]!(),
    },
  )
  await waitFor(() => expect(reads(bff)).toHaveLength(2))
  const native = inputOf(part(main, STRATA), NATIVE)
  await waitFor(() => errorUnder(native, en('api-comment-markers', 'native')))
  expect(document.activeElement, 'focus stays on the refused row').toBe(native)
  expect(native.value, 'the edit is kept').toBe('/m/new;gguf')
  expect(inputOf(part(main, LLAMA), CTX).value).toBe('4096')
  typeIn(native, '/m/new.gguf')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(saves(bff)).toHaveLength(2))
  expect(saves(bff)[1]).toEqual({
    revision: 'doc-r2',
    forms: { strata: { native: '/m/new.gguf' } },
  })
})

test.each([
  [503, 'client-unavailable', ['llama.cpp'], 2],
  [504, 'client-timeout', ['llama.cpp'], 2],
  [503, 'client-unavailable', [], 1],
  [422, 'comment-markers', [], 1],
] as const)(
  'a %i %s with saved %j makes %i reads of the document (121 MP121.10)',
  async (status, key, saved, expected) => {
    const { bff } = await saveWith(
      (m) => typeIn(inputOf(part(m, SHARED), TEMPERATURE), '0.5'),
      profileDocument(),
      {
        modelDocument: docs(
          profileDocument(),
          profileDocument({ revision: 'doc-r2' }),
        ),
        modelDocumentSave: () =>
          reply(status, {
            key,
            args: [],
            ...(status === 422 ? { field: 'temperature', part: 'model' } : {}),
            saved,
          }),
      },
    )
    await quiet(bff)
    expect(reads(bff)).toHaveLength(expected)
  },
)

// ── MP121.11: a profile with no form ────────────────────────────────────

const NO_FORM = () =>
  profileDocument({ forms: { 'llama.cpp': null, strata: null } })

test('121 MP121.11: a profile with no form shows the Notice above the cards and no engine part', async () => {
  const { main } = await open(NO_FORM())
  // 123b SL123.8: "Model profiles" is a link inside the Notice, so it is read
  // whole from the element.
  const notice = [...main.querySelectorAll<HTMLElement>('.notice')].find(
    (n) =>
      n.textContent ===
      en('model-profile-no-engine-notice', en('nav-model-profiles')),
  )!
  expect(notice, 'the Notice').toBeDefined()
  expect(
    before(notice, within(main).getByRole('heading', { name: SAMPLING })),
    'the Notice is above the cards',
  ).toBe(true)
  for (const name of [LLAMA, STRATA])
    expect(h2s(main), `no ${name} part`).not.toContain(name)
})

test('121 MP121.11: its Sampling card is read-only and its Tags card works', async () => {
  const { main } = await open(NO_FORM())
  const sampling = within(main)
    .getByRole('heading', { name: SAMPLING })
    .closest('section')!
  const controls = sampling.querySelectorAll<HTMLInputElement>('input, select')
  expect(controls.length, 'the card has its controls').toBeGreaterThan(0)
  for (const c of controls) expect(c.disabled, c.id).toBe(true)
  const add = within(main).getByRole('button', { name: en('instance-tag-add') })
  expect(add.getAttribute('aria-disabled')).not.toBe('true')
  expect((add as HTMLButtonElement).disabled).toBe(false)
})

test('121 MP121.11: it has no Save bar', async () => {
  const { main } = await open(NO_FORM())
  expect(
    within(main).queryByRole('button', { name: en('save-button') }),
  ).toBeNull()
  expect(main.querySelector('.save-bar')).toBeNull()
})

// ── The user's clarification (2026-12-22): a form only one engine serves ──

const STRATA_ONLY = () =>
  profileDocument({ forms: { 'llama.cpp': null, strata: strataForm() } })
const LLAMA_ONLY = () =>
  profileDocument({ forms: { 'llama.cpp': llamaForm(), strata: null } })

test('121 clarification: a Strata-only profile shows Every engine and Strata, no llama.cpp part and none of its cards', async () => {
  const { main } = await open(STRATA_ONLY())
  openCards(main)
  expect(h2s(main).filter((n) => [SHARED, LLAMA, STRATA].includes(n))).toEqual([
    SHARED,
    STRATA,
  ])
  for (const k of [
    'model-profile-assets',
    'model-profile-resource-context',
    'model-profile-kv-cache',
    'model-profile-advanced',
  ])
    expect(
      within(main).queryByRole('heading', { name: en(k) }),
      `no ${k}`,
    ).toBeNull()
})

test('121 clarification: a save of a Strata-only profile sends no llama.cpp form, and none after a shared edit either', async () => {
  const { bff } = await saveWith((m) => {
    typeIn(inputOf(part(m, SHARED), TEMPERATURE), '0.5')
    typeIn(inputOf(part(m, STRATA), NATIVE), '/m/new.gguf')
  }, STRATA_ONLY())
  const body = saves(bff)[0] as { forms: Record<string, unknown> }
  expect(Object.keys(body.forms)).toEqual(['strata'])
  expect(body).toEqual({
    revision: 'doc-r1',
    values: { temperature: '0.5' },
    forms: { strata: { native: '/m/new.gguf' } },
  })
})

test('121 clarification: a Strata-only profile offers no way to add a llama.cpp form', async () => {
  const { main } = await open(STRATA_ONLY())
  expect(
    within(part(main, STRATA)).getByRole('heading', {
      name: en('strata-model-files'),
    }),
    'the page is drawn (positive control)',
  ).toBeTruthy()
  expect(
    within(main).queryAllByRole('button', {
      name: /(add|prepare|convert).*llama/i,
    }),
  ).toEqual([])
  expect(
    within(main).queryByRole('button', { name: en('prepare-open-add') }),
    'no prepare for Strata on a profile that is Strata already',
  ).toBeNull()
})

test('121 clarification: a llama.cpp-only profile shows no Strata part, and a save sends no Strata form', async () => {
  const { bff, main } = await saveWith((m) => {
    typeIn(inputOf(part(m, SHARED), TEMPERATURE), '0.5')
    typeIn(inputOf(part(m, LLAMA), CTX), '4096')
  }, LLAMA_ONLY())
  expect(hasPart(main, LLAMA), 'the llama.cpp part (positive control)').toBe(
    true,
  )
  expect(hasPart(main, STRATA)).toBe(false)
  expect(
    within(main).queryByRole('heading', { name: en('strata-model-files') }),
  ).toBeNull()
  expect(saves(bff)).toEqual([
    {
      revision: 'doc-r1',
      values: { temperature: '0.5' },
      forms: { 'llama.cpp': { 'n-predict': '4096' } },
    },
  ])
})

test('121 clarification: on a node with one engine a llama.cpp-only profile offers no way to add a Strata form (D2)', async () => {
  const { main } = await open(LLAMA_ONLY(), { engines: undefined })
  expect(
    within(main).getByRole('heading', { name: en('model-profile-assets') }),
    'the page is drawn (positive control)',
  ).toBeTruthy()
  expect(
    within(main).queryByRole('button', { name: en('prepare-open-add') }),
  ).toBeNull()
})

test('121 clarification (MP121.12): on a node with two engines a llama.cpp profile still offers Add to Strata', async () => {
  const { main } = await open(LLAMA_ONLY())
  expect(
    within(main).getByRole('button', { name: en('prepare-open-add') }),
  ).toBeTruthy()
})

// ── MP121.10b and the review's rulings ──────────────────────────────────

/** The bar's alerts, as text. */
const barAlerts = (main: HTMLElement) =>
  within(main.querySelector<HTMLElement>('.save-bar')!)
    .queryAllByRole('alert')
    .map((a) => a.textContent)

const SPEC = en('strata-model-spec')

/** A row's clash lines, as text: the value sits in its own span, so the whole
 * line is read by its textContent. */
const clashLines = (scope: HTMLElement) =>
  [...scope.querySelectorAll('p.field-elsewhere')].map((p) => p.textContent)

const specDoc = (spec: string, revision: string) =>
  profileDocument({
    revision,
    forms: { 'llama.cpp': llamaForm(), strata: strataForm({ spec }) },
  })

test('121 MP121.10b: after a 409 a Strata key both sides changed shows the clash under its row and in the bar', async () => {
  const { main } = await saveWith(
    (m) => typeIn(inputOf(part(m, STRATA), SPEC), '3'),
    specDoc('2', 'doc-r1'),
    {
      modelDocument: docs(specDoc('2', 'doc-r1'), specDoc('4', 'doc-r2')),
      modelDocumentSave: () =>
        reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
    },
  )
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([en('save-rebased-clash', SPEC)]),
  )
  const spec = row(part(main, STRATA), SPEC)
  expect(clashLines(spec)).toEqual([en('field-changed-elsewhere', '4')])
  expect(
    within(spec).getByRole('button', {
      name: en('field-use-elsewhere-for', SPEC),
    }),
  ).toBeTruthy()
  expect(inputOf(part(main, STRATA), SPEC).value, 'the edit stays').toBe('3')
})

test('121 MP121.10b: a re-read outside a save that adopts a new revision refreshes the Strata base', async () => {
  const doc = (native: string, revision: string) =>
    profileDocument({
      revision,
      forms: { 'llama.cpp': llamaForm(), strata: strataForm({ native }) },
    })
  const { bff, main } = await open(doc('/m/old.gguf', 'doc-r1'), {
    modelDocument: docs(
      doc('/m/old.gguf', 'doc-r1'),
      doc('/m/theirs.gguf', 'doc-r2'),
    ),
    // The refusal reads the profile again beside the form.
    modelProfileDelete: () =>
      reply(409, {
        key: 'model-profile-assigned',
        args: [DOCUMENT_ID, 'Coder'],
      }),
  })
  openCards(main)
  expect(inputOf(part(main, STRATA), NATIVE).value).toBe('/m/old.gguf')
  fireEvent.click(
    within(main).getByRole('button', { name: en('model-profile-delete') }),
  )
  fireEvent.click(
    await within(main).findByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() => expect(reads(bff)).toHaveLength(2))
  await waitFor(() =>
    expect(inputOf(part(main, STRATA), NATIVE).value).toBe('/m/theirs.gguf'),
  )
})

test.each([
  ['a profile on both engines', () => profileDocument()],
  ['a Strata-only profile', () => STRATA_ONLY()],
] as const)(
  '121 MP121.10b: Expand all and Collapse all act on the Strata cards too, on %s',
  async (_what, doc) => {
    const { main } = await open(doc())
    const expanded = () =>
      ['strata-model-files', 'strata-model-speculation'].map((key) =>
        within(part(main, STRATA))
          .getByRole('button', { name: en(key) })
          .getAttribute('aria-expanded'),
      )
    fireEvent.click(
      within(main).getByRole('button', { name: en('cards-expand-all') }),
    )
    expect(expanded(), 'all opened').toEqual(['true', 'true'])
    fireEvent.click(
      within(main).getByRole('button', { name: en('cards-collapse-all') }),
    )
    expect(expanded(), 'all closed').toEqual(['false', 'false'])
  },
)

test('121 MP121.10b: an unavailable Strata holding a value the client check refuses does not block a shared save, and no Strata form is sent', async () => {
  const { bff } = await saveWith(
    (m) => typeIn(inputOf(part(m, SHARED), TEMPERATURE), '0.5'),
    profileDocument({
      forms: {
        'llama.cpp': llamaForm(),
        strata: strataForm({ spec: 'abc' }, { available: false }),
      },
    }),
  )
  expect(saves(bff)).toEqual([
    { revision: 'doc-r1', values: { temperature: '0.5' } },
  ])
})

test.each([
  ['model-profile-neutral-in-form', ['temperature']],
  ['model-profile-neutral-name', ['temp', 'temperature']],
  ['model-profile-engine-key', ['ctx-size']],
] as const)(
  '121 MP121.10b: a 422 %s says the text of the brief in the bar',
  async (key, args) => {
    const { main } = await saveWith(
      (m) => typeIn(inputOf(part(m, SHARED), TEMPERATURE), '0.5'),
      profileDocument(),
      {
        modelDocumentSave: () =>
          reply(422, {
            key,
            args,
            field: args[0],
            part: 'model',
            saved: [],
          }),
      },
    )
    await waitFor(() =>
      expect(barAlerts(main)).toEqual([
        en('save-refused', en(`api-${key}`, ...args)),
      ]),
    )
  },
)

test('121 MP121.10b: on a cold deep link the Tags text and its focus survive the part headings appearing when /api/engines answers late', async () => {
  const gate = deferred()
  const { main } = await open(LLAMA_ONLY(), { engines: () => gate.promise })
  expect(hasPart(main, SHARED), 'no part before the engines answer').toBe(false)
  fireEvent.click(
    within(main).getByRole('button', { name: en('instance-tag-add') }),
  )
  const box = document.activeElement as HTMLInputElement
  expect(box.tagName).toBe('INPUT')
  fireEvent.change(box, { target: { value: 'fas' } })
  gate.resolve(reply(200, ENGINES_TWO))
  await waitFor(() => expect(hasPart(main, SHARED)).toBe(true))
  expect(box.isConnected, 'the same field').toBe(true)
  expect(box.value).toBe('fas')
  expect(document.activeElement).toBe(box)
})

test.each([
  ['a llama.cpp', LLAMA, CTX, '4096', '8192'],
  ['a Strata', STRATA, NATIVE, '/m/mine.gguf', '/m/theirs.gguf'],
] as const)(
  '121 MP121.10b: a re-read outside a save that changes %s key the user has edited shows the clash line under its row',
  async (_what, partName, label, mine, theirs) => {
    const doc = (values: Record<string, string>, revision: string) =>
      profileDocument({
        revision,
        forms: {
          'llama.cpp': llamaForm(partName === LLAMA ? values : {}),
          strata: strataForm(partName === STRATA ? values : {}),
        },
      })
    const key = partName === LLAMA ? 'n-predict' : 'native'
    const old = partName === LLAMA ? '2048' : '/m/old.gguf'
    const { bff, main } = await open(doc({ [key]: old }, 'doc-r1'), {
      modelDocument: docs(
        doc({ [key]: old }, 'doc-r1'),
        doc({ [key]: theirs }, 'doc-r2'),
      ),
      modelProfileDelete: () =>
        reply(409, {
          key: 'model-profile-assigned',
          args: [DOCUMENT_ID, 'Coder'],
        }),
    })
    openCards(main)
    typeIn(inputOf(part(main, partName), label), mine)
    fireEvent.click(
      within(main).getByRole('button', { name: en('model-profile-delete') }),
    )
    fireEvent.click(
      await within(main).findByRole('button', { name: en('confirm-delete') }),
    )
    await waitFor(() => expect(reads(bff)).toHaveLength(2))
    await waitFor(() =>
      expect(clashLines(row(part(main, partName), label))).toEqual([
        en('field-changed-elsewhere', theirs),
      ]),
    )
    expect(
      within(row(part(main, partName), label)).getByRole('button', {
        name: en('field-use-elsewhere-for', label),
      }),
    ).toBeTruthy()
    expect(inputOf(part(main, partName), label).value, 'the edit stays').toBe(
      mine,
    )
  },
)

// ── The browser review: MP121.18 to MP121.23 ────────────────────────────

function rect(top: number, bottom: number): DOMRect {
  return {
    top,
    bottom,
    left: 0,
    right: 100,
    width: 100,
    height: bottom - top,
    x: 0,
    y: top,
    toJSON() {},
  } as DOMRect
}

/** A layout for `focusControl` (FocusScroll50.test.ts): the Save bar starts at
 * 500, --space-3 is 12, and a field ends at 560, 72 under the line it has to
 * clear. Answers the spy on the page's scroll. */
function underTheBar() {
  document.documentElement.style.setProperty('--space-3', '12px')
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      if (this.classList.contains('save-bar')) return rect(500, 580)
      if (this.classList.contains('field')) return rect(472, 560)
      return rect(480, 500)
    },
  )
  const scrollBy = vi.fn()
  vi.stubGlobal('scrollBy', scrollBy)
  return scrollBy
}

const CONFLICT = () =>
  reply(409, { key: 'model-profile-changed-elsewhere', args: [] })

test('121 MP121.18: the Strata row a 409 clash focuses is scrolled clear of the Save bar', async () => {
  let scrollBy = vi.fn()
  const { main } = await saveWith(
    (m) => {
      typeIn(inputOf(part(m, STRATA), SPEC), '3')
      scrollBy = underTheBar()
    },
    specDoc('2', 'doc-r1'),
    {
      modelDocument: docs(specDoc('2', 'doc-r1'), specDoc('4', 'doc-r2')),
      modelDocumentSave: CONFLICT,
    },
  )
  await waitFor(() =>
    expect(document.activeElement).toBe(inputOf(part(main, STRATA), SPEC)),
  )
  expect(scrollBy).toHaveBeenCalledWith({ top: 72 })
})

test('121 MP121.18: the Strata row a 422 refusal focuses is scrolled clear of the Save bar', async () => {
  let scrollBy = vi.fn()
  const { main } = await saveWith(
    (m) => {
      typeIn(inputOf(part(m, STRATA), NATIVE), '/m/new;gguf')
      scrollBy = underTheBar()
    },
    profileDocument(),
    {
      modelDocumentSave: () =>
        reply(422, {
          key: 'comment-markers',
          args: ['native'],
          field: 'native',
          part: 'strata',
          saved: [],
        }),
    },
  )
  const native = inputOf(part(main, STRATA), NATIVE)
  await waitFor(() => errorUnder(native, en('api-comment-markers', 'native')))
  expect(document.activeElement).toBe(native)
  expect(scrollBy).toHaveBeenCalledWith({ top: 72 })
})

test('121 MP121.18: the Strata row a client check focuses is scrolled clear of the Save bar', async () => {
  const { bff, main } = await open(specDoc('2', 'doc-r1'))
  openCards(main)
  const spec = inputOf(part(main, STRATA), SPEC)
  typeIn(spec, 'abc')
  const scrollBy = underTheBar()
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(document.activeElement).toBe(spec))
  expect(saves(bff), 'the check sends nothing').toEqual([])
  expect(scrollBy).toHaveBeenCalledWith({ top: 72 })
})

test('121 MP121.18: the Strata row "Use this value" focuses is scrolled clear of the Save bar', async () => {
  const { main } = await saveWith(
    (m) => typeIn(inputOf(part(m, STRATA), SPEC), '3'),
    specDoc('2', 'doc-r1'),
    {
      modelDocument: docs(specDoc('2', 'doc-r1'), specDoc('4', 'doc-r2')),
      modelDocumentSave: CONFLICT,
    },
  )
  const use = await within(main).findByRole('button', {
    name: en('field-use-elsewhere-for', SPEC),
  })
  const scrollBy = underTheBar()
  fireEvent.click(use)
  const spec = inputOf(part(main, STRATA), SPEC)
  expect(spec.value).toBe('4')
  expect(document.activeElement).toBe(spec)
  expect(scrollBy).toHaveBeenCalledWith({ top: 72 })
})

test.each([
  ['strata-model-files', 2],
  ['strata-model-speculation', 1],
] as const)(
  '121 MP121.19: the folded Strata card %s with %i changed rows says so in its heading',
  async (card, count) => {
    const { main } = await open()
    openCards(main)
    const strata = part(main, STRATA)
    const toggle = within(strata).getByRole('button', { name: en(card) })
    if (card === 'strata-model-files') {
      typeIn(inputOf(strata, NATIVE), '/m/new.gguf')
      typeIn(inputOf(strata, en('strata-model-pack')), '/p/new')
    } else {
      fireEvent.click(boxOf(strata, SPEC))
      typeIn(inputOf(strata, SPEC), '3')
    }
    expect(toggle.textContent, 'an open card shows no count').toBe(en(card))
    fireEvent.click(toggle)
    expect(toggle.getAttribute('aria-expanded')).toBe('false')
    expect(toggle.querySelector('.card-changed')?.textContent).toBe(
      en('card-changed', `${count}`),
    )
  },
)

/** The top-level rules of index.css: selector and declarations. */
const RULES = (() => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  return [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
    .filter(
      (m) =>
        css.slice(0, m.index).split('{').length ===
        css.slice(0, m.index).split('}').length,
    )
    .map((m) => ({ sel: m[1]!.trim(), body: m[2]! }))
})()

/** The bottom margins the sheet's rules give an element, in sheet order. */
function bottomMargins(el: Element): string[] {
  const out: string[] = []
  for (const r of RULES) {
    let hit: boolean
    try {
      hit = el.matches(r.sel)
    } catch {
      hit = false
    }
    if (!hit) continue
    for (const d of r.body.split(';')) {
      const [name, value] = d.split(':').map((x) => x.trim())
      if (value === undefined) continue
      const parts = value.match(/var\([^)]*\)|[^\s]+/g) ?? []
      if (name === 'margin-bottom') out.push(value)
      if (name === 'margin') out.push(parts[2] ?? parts[0]!)
      if (name === 'margin-block') out.push(parts[1] ?? parts[0]!)
    }
  }
  return out
}

/** The status wrapper right above the Assets card, on a page whose model-info
 * says `known` of the architecture. */
async function archWrapper(known: boolean) {
  const { main } = await open(LLAMA_ONLY(), {
    engines: undefined,
    modelInfo: {
      model: '/m/swift.gguf',
      info: {
        blockCount: 48,
        moe: false,
        expertCount: 0,
        expertUsed: 0,
        tensors: null,
        tensorsTruncated: false,
        mtpHeads: 0,
        architecture: 'newarch',
        architectureKnown: known,
      },
      reason: null,
    },
  })
  const assets = document
    .getElementById('model-profile-card-assets')!
    .closest('section')!
  await waitFor(() =>
    expect(assets.previousElementSibling?.getAttribute('role')).toBe('status'),
  )
  if (!known)
    await waitFor(() =>
      expect(main.querySelector('[role="status"] > .notice')).not.toBeNull(),
    )
  return assets.previousElementSibling as HTMLElement
}

test('121 MP121.20: the unknown-architecture notice stands --space-3 above the Assets card', async () => {
  const wrapper = await archWrapper(false)
  const margins = [
    ...bottomMargins(wrapper),
    ...bottomMargins(wrapper.querySelector('.notice')!),
  ].filter((v) => v !== '0')
  expect(margins).toContain('var(--space-3)')
  expect(margins.filter((v) => v !== 'var(--space-3)')).toEqual([])
})

test('121 MP121.20: with no notice the empty status wrapper takes no space', async () => {
  const wrapper = await archWrapper(true)
  expect(wrapper.children).toHaveLength(0)
  expect(bottomMargins(wrapper).filter((v) => v !== '0')).toEqual([])
})

test('121 MP121.21: with no part heading drawn, a visually hidden h2 "Model profile settings" opens the settings section', async () => {
  const { main } = await open(LLAMA_ONLY(), { engines: undefined })
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('model-profile-settings-title'),
  })
  expect(h2.classList.contains('visually-hidden')).toBe(true)
  const section = h2.parentElement!
  expect(section.tagName).toBe('SECTION')
  expect(section.firstElementChild).toBe(h2)
  expect(
    section.contains(
      within(main).getByRole('heading', { name: en('model-profile-tags') }),
    ),
    'the cards are under it',
  ).toBe(true)
  expect(
    section.contains(saveButton(main)),
    'the section is the settings one',
  ).toBe(true)
})

/** A document whose three parts each have one key, `theirs` or not. */
function threeParts(theirs: boolean) {
  return profileDocument({
    revision: theirs ? 'doc-r2' : 'doc-r1',
    values: { temperature: theirs ? '0.9' : '0.6', 'top-k': '20' },
    forms: {
      'llama.cpp': llamaForm({ 'n-predict': theirs ? '8192' : '2048' }),
      strata: strataForm({ spec: theirs ? '4' : '2' }),
    },
  })
}

/** The delete's 409: the page reads the document again beside the form, the
 * read held until the answer is given. */
async function deleteRefused(options: BffOptions = {}) {
  const gate = deferred()
  const ready = await open(threeParts(false), {
    modelDocument: (_id: string, n: number) =>
      n === 1 ? reply(200, threeParts(false)) : gate.promise,
    modelProfileDelete: () =>
      reply(409, {
        key: 'model-profile-assigned',
        args: [DOCUMENT_ID, 'Coder'],
      }),
    ...options,
  })
  openCards(ready.main)
  return { ...ready, gate }
}

async function pressDelete(main: HTMLElement, bff: Bff) {
  fireEvent.click(
    within(main).getByRole('button', { name: en('model-profile-delete') }),
  )
  fireEvent.click(
    await within(main).findByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() => expect(reads(bff)).toHaveLength(2))
  await waitFor(() => expect(barAlerts(main)).not.toEqual([]))
}

test('121 MP121.22: a read outside a save that clashes says so in the Save bar, naming the rows of every part, keeping the confirm refusal, the focus and the folded cards', async () => {
  const { bff, main, gate } = await deleteRefused()
  typeIn(inputOf(part(main, SHARED), TEMPERATURE), '0.5')
  typeIn(inputOf(part(main, LLAMA), CTX), '4096')
  typeIn(inputOf(part(main, STRATA), SPEC), '3')
  fireEvent.click(
    within(main).getByRole('button', { name: en('cards-collapse-all') }),
  )
  await pressDelete(main, bff)
  const refused = barAlerts(main)
  const focused = document.activeElement
  gate.resolve(reply(200, threeParts(true)))
  await waitFor(() =>
    expect(barAlerts(main)).toContain(
      en('save-rebased-clash', [TEMPERATURE, CTX, SPEC].join(', ')),
    ),
  )
  expect(barAlerts(main), 'the refusal stays').toEqual(
    expect.arrayContaining(refused),
  )
  expect(document.activeElement, 'no focus move').toBe(focused)
  expect(
    main.querySelectorAll('h3 button[aria-expanded="true"]'),
    'no card opens',
  ).toHaveLength(0)
})

test('121 MP121.22: an earlier refusal the Save bar shows stays through such a read', async () => {
  const { bff, main, gate } = await deleteRefused({
    modelDocumentSave: () =>
      reply(422, {
        key: 'comment-markers',
        args: ['temperature'],
        field: 'temperature',
        part: 'model',
        saved: [],
      }),
  })
  typeIn(inputOf(part(main, SHARED), TEMPERATURE), '0.5')
  fireEvent.click(saveButton(main))
  const refusal = en('save-refused', en('api-comment-markers', 'temperature'))
  await waitFor(() => expect(barAlerts(main)).toContain(refusal))
  await pressDelete(main, bff)
  gate.resolve(reply(200, threeParts(true)))
  await waitFor(() =>
    expect(clashLines(row(part(main, SHARED), TEMPERATURE))).toHaveLength(1),
  )
  expect(barAlerts(main)).toContain(refusal)
})

test('121 MP121.22: a row whose clash line has gone is not named by the note of a later read', async () => {
  const doc = (revision: string, ctx: string, temperature: string) =>
    profileDocument({
      revision,
      values: { temperature, 'top-k': '20' },
      forms: {
        'llama.cpp': llamaForm({ 'n-predict': ctx }),
        strata: strataForm(),
      },
    })
  const { bff, main } = await open(doc('doc-r1', '2048', '0.6'), {
    modelDocument: docs(
      doc('doc-r1', '2048', '0.6'),
      doc('doc-r2', '8192', '0.6'),
      doc('doc-r3', '8192', '0.9'),
    ),
    modelDocumentSave: CONFLICT,
    modelProfileDelete: () =>
      reply(409, {
        key: 'model-profile-assigned',
        args: [DOCUMENT_ID, 'Coder'],
      }),
  })
  openCards(main)
  const ctxRow = () => row(part(main, LLAMA), CTX)
  typeIn(inputOf(part(main, LLAMA), CTX), '4096')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(clashLines(ctxRow()), 'the line shows').toEqual([
      en('field-changed-elsewhere', '8192'),
    ]),
  )
  typeIn(inputOf(part(main, LLAMA), CTX), '8192')
  expect(clashLines(ctxRow()), 'the line has gone').toEqual([])
  typeIn(inputOf(part(main, SHARED), TEMPERATURE), '0.5')
  fireEvent.click(
    within(main).getByRole('button', { name: en('model-profile-delete') }),
  )
  fireEvent.click(
    await within(main).findByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() => expect(reads(bff)).toHaveLength(3))
  await waitFor(() =>
    expect(clashLines(row(part(main, SHARED), TEMPERATURE))).toHaveLength(1),
  )
  await quiet(bff)
  expect(barAlerts(main)).toContain(en('save-rebased-clash', TEMPERATURE))
})

test('121 MP121.22: a read outside a save with no clash says nothing', async () => {
  const { bff, main, gate } = await deleteRefused()
  typeIn(inputOf(part(main, STRATA), NATIVE), '/m/mine.gguf')
  await pressDelete(main, bff)
  const refused = barAlerts(main)
  gate.resolve(reply(200, threeParts(true)))
  await waitFor(() =>
    expect(inputOf(part(main, SHARED), TEMPERATURE).value).toBe('0.9'),
  )
  await quiet(bff)
  expect(barAlerts(main)).toEqual(refused)
  expect(main.textContent).not.toContain(en('save-rebased'))
})

const jumpList = (main: HTMLElement) => [
  ...within(main)
    .getByRole('navigation', { name: en('model-profile-jump-label') })
    .querySelectorAll<HTMLElement>('ul button'),
]

test('121 MP121.23: on a page with both forms the jump list ends with Model files and Speculation', async () => {
  const { main } = await open()
  expect(
    jumpList(main)
      .map((b) => b.textContent)
      .slice(-2),
  ).toEqual([en('strata-model-files'), en('strata-model-speculation')])
})

test.each(['strata-model-files', 'strata-model-speculation'] as const)(
  '121 MP121.23: the jump entry %s opens its folded card and focuses its heading',
  async (card) => {
    const { main } = await open()
    fireEvent.click(
      within(main).getByRole('button', { name: en('cards-collapse-all') }),
    )
    const toggle = within(part(main, STRATA)).getByRole('button', {
      name: en(card),
    })
    const entry = jumpList(main).find((b) => b.textContent === en(card))
    expect(entry, `an entry ${en(card)}`).toBeDefined()
    fireEvent.click(entry!)
    expect(toggle.getAttribute('aria-expanded')).toBe('true')
    expect(document.activeElement).toBe(toggle.closest('h3'))
  },
)

test('121 MP121.23: a page with no llama.cpp form draws no jump list', async () => {
  const { main } = await open(STRATA_ONLY())
  expect(
    within(main).queryByRole('navigation', {
      name: en('model-profile-jump-label'),
    }),
  ).toBeNull()
})
