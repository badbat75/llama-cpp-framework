// Brief 98c (S7wc, fe/briefs/98c-strata-model-profile.md) criteria 98c.1 to
// 98c.8: the Strata model profile page at #/profiles/model/<id>, drawn by the
// Strata form when the document's engine is strata. Criterion 98c.8's
// keyboard, screen reader, 320 px, 200 %, dark and forced colours parts are
// the UX check's (fe/ux/check.js STRATA_STATES), not pinned here. A llama.cpp
// model profile page keeps its page (the guard at the end). Names: `98 98c.n:`.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileHref } from './route.ts'
import {
  before,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/profiles/model/strata-a'
const PUT = '/api/profiles/model/strata-a'
/** The names the page reads: the model profile is named by its own document. */
const NAMES = {
  server: {},
  instance: {},
  model: { 'strata-a': 'strata-a' },
}
/** The file's values of a complete profile (pack and native named). */
const BASE_VALUES = {
  pack: '/var/lib/private-ai/strata/packs/qwen',
  native: '/var/lib/private-ai/strata/models/qwen.gguf',
}
/** The three cards, in the order the page draws them (brief 98c section 2). */
const CARDS = [
  'strata-model-files',
  'strata-model-speculation',
  'strata-model-sampling',
] as const
/** The rows of the first card, in its table order (brief 98c section 2). */
const FILE_ROWS = [
  'strata-model-shape',
  'strata-model-arch',
  'strata-model-pack',
  'strata-model-native',
  'strata-model-ple',
  'strata-model-dense',
  'strata-model-mtp',
  'strata-model-expert',
  'strata-model-expert-save',
  'strata-model-tokenizer',
  'strata-model-mmproj',
] as const
/** The path rows of the first card (text fields, not selects). */
const PATH_ROWS = FILE_ROWS.filter((k) => k !== 'strata-model-shape')
/** The numeric rows of the Speculation card (DefaultBox rows). */
const SPEC_ROWS = ['strata-model-spec', 'strata-model-spec-min-p'] as const
/** The six sampling rows, then the effort text (brief 98c section 2). */
const SAMPLING_ROWS = [
  'strata-model-temperature',
  'strata-model-top-p',
  'strata-model-top-k',
  'strata-model-min-p',
  'strata-model-presence',
  'strata-model-repetition',
  'strata-model-effort',
] as const

type RowKey =
  | (typeof FILE_ROWS)[number]
  | (typeof SPEC_ROWS)[number]
  | (typeof SAMPLING_ROWS)[number]

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt(HASH)
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** A Strata model profile's document as GET /api/profiles/model/strata-a
 * reads it (brief 98c section 1). `values` holds the keys the file has. */
function strataDoc(
  values: Record<string, string> = BASE_VALUES,
  extra: Record<string, unknown> = {},
) {
  return {
    id: 'strata-a',
    name: 'strata-a',
    engine: 'strata',
    engineAvailable: true,
    values,
    projectUrl: null,
    revision: 'r-strata-m1',
    usedBy: [],
    tags: [],
    shadows: [],
    ...extra,
  }
}

/** The Strata page, with its first card drawn. */
async function strata(
  doc: Record<string, unknown> = strataDoc(),
  options: BffOptions = {},
) {
  const bff = fakeBff({
    profileNames: NAMES,
    modelProfile: () => reply(200, doc),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'heading',
    { name: en(CARDS[0]) },
    { timeout: 1500 },
  )
  return { bff, main }
}

/** A row's fieldset, named by its label. */
function row(main: HTMLElement, key: RowKey) {
  return within(main).getByRole('group', { name: en(key) })
}

/** A path or number row's text input, named by its label. */
function textOf(main: HTMLElement, key: RowKey) {
  return within(row(main, key)).getByRole('textbox', {
    name: en(key),
  }) as HTMLInputElement
}

/** The Shape row's select. */
function selectOf(main: HTMLElement, key: RowKey) {
  return within(row(main, key)).getByRole('combobox', {
    name: en(key),
  }) as HTMLSelectElement
}

/** A DefaultBox row's box: ticked = the default (absent from the file). */
function boxOf(main: HTMLElement, key: RowKey) {
  return within(row(main, key)).getByRole('checkbox', {
    name: en('option-default'),
  }) as HTMLInputElement
}

/** Opens a folded card by its toggle: Speculation and Sampling and reasoning
 * start folded (brief 98c section 2). */
function openCard(main: HTMLElement, card: (typeof CARDS)[number]) {
  const toggle = within(main).getByRole('button', { name: en(card) })
  if (toggle.getAttribute('aria-expanded') === 'false') fireEvent.click(toggle)
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** Ticks a DefaultBox row off, the way a user does before typing (its input is
 * disabled while the box is ticked). */
function untickRow(main: HTMLElement, key: RowKey) {
  const box = boxOf(main, key)
  if (box.checked) fireEvent.click(box)
}

/** The text of a select's selected option. */
function selectedText(select: HTMLSelectElement): string {
  return select.options[select.selectedIndex]?.textContent ?? ''
}

/** A refusal shown under a control: aria-invalid, and an error the
 * aria-describedby names that holds `text`, after the control. */
function errorUnder(el: HTMLElement, text: string) {
  expect(el.getAttribute('aria-invalid'), 'aria-invalid').toBe('true')
  const error = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id))
    .find((e) => e !== null && e.textContent === text)
  expect(error, `the error ${text} is linked`).toBeDefined()
  expect(before(el, error!), 'the error follows the control').toBe(true)
}

/** The About toggle of a row: its name is "About" and the label. */
function about(main: HTMLElement, key: RowKey) {
  return within(main).getByRole('button', {
    name: `${en('field-about')} ${en(key)}`,
  })
}

/** The PUT bodies the page sent to the profile. */
function saves(bff: { to: (m: string, p: string) => { body: unknown }[] }) {
  return bff.to('PUT', PUT)
}

// ── 98c.1: the page's parts ─────────────────────────────────────────────

test('98 98c.1: the page draws exactly the three cards, in order: Model files, Speculation, Sampling and reasoning', async () => {
  const { main } = await strata()
  for (const card of CARDS) {
    expect(
      within(main).getByRole('heading', { name: en(card) }),
      `the ${card} card`,
    ).toBeTruthy()
  }
  expect(
    before(
      within(main).getByRole('heading', { name: en(CARDS[0]) }),
      within(main).getByRole('heading', { name: en(CARDS[1]) }),
    ),
    'Model files comes before Speculation',
  ).toBe(true)
  expect(
    before(
      within(main).getByRole('heading', { name: en(CARDS[1]) }),
      within(main).getByRole('heading', { name: en(CARDS[2]) }),
    ),
    'Speculation comes before Sampling and reasoning',
  ).toBe(true)
})

test('98 98c.1: a Strata model page draws none of the llama.cpp parts: Assets, GGUF facts, the llama.cpp cards, a file picker or a Hugging Face control', async () => {
  const { main } = await strata()
  for (const heading of [
    'Assets',
    'Resource / context',
    'KV cache',
    'Embeddings',
    'Sampling overrides',
  ]) {
    expect(
      within(main).queryByRole('heading', { name: heading }),
      `no ${heading} card`,
    ).toBeNull()
  }
  expect(
    within(main).queryByRole('button', { name: /browse/i }),
    'no browse button',
  ).toBeNull()
  expect(
    within(main).queryByText(/hugging face/i),
    'no Hugging Face control',
  ).toBeNull()
})

test('98 98c.1: the page keeps its shell: the name pencil, the summary naming Strata, Tags, Used by, Delete and the Save bar', async () => {
  const { main } = await strata()
  expect(
    within(main).getByRole('button', { name: en('profile-name-edit') }),
  ).toBeTruthy()
  const summary = main.querySelector('.model-profile-summary')
  expect(summary?.textContent ?? '', 'the summary names the engine').toContain(
    en('engine-name-strata'),
  )
  expect(
    within(main).getByRole('heading', { name: en('model-profile-tags') }),
  ).toBeTruthy()
  expect(
    within(main).getByRole('heading', {
      name: en('model-profiles-column-used-by'),
    }),
  ).toBeTruthy()
  expect(
    within(main).getByRole('button', { name: en('model-profile-delete') }),
  ).toBeTruthy()
  expect(saveButton(main)).toBeTruthy()
})

test('98 98c.1: a llama.cpp model profile keeps its page: the Assets card is drawn (guard)', async () => {
  startAt('#/profiles/model/Qwen3-27B')
  fakeBff({ modelProfile: () => reply(200, modelProfileDoc()) })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'heading',
    { name: /Assets/ },
    { timeout: 1500 },
  )
  expect(
    within(main).queryByRole('heading', { name: en(CARDS[0]) }),
    'no Strata card on a llama.cpp page',
  ).toBeNull()
})

// ── 98c.2: the read and the save ────────────────────────────────────────

test('98 98c.2: a row shows the value the file has: the path as written, Shape absent is its box ticked (108c)', async () => {
  const { main } = await strata(
    strataDoc({ ...BASE_VALUES, arch: 'qwen35moe' }),
  )
  expect(textOf(main, 'strata-model-arch').value).toBe('qwen35moe')
  expect(textOf(main, 'strata-model-pack').value).toBe(BASE_VALUES.pack)
  expect(boxOf(main, 'strata-model-shape').checked).toBe(true)
  expect(selectedText(selectOf(main, 'strata-model-shape'))).toBe(
    en('strata-model-shape-general'),
  )
})

test('98 98c.2: a Shape the file names is selected by its name: q4_lite', async () => {
  const { main } = await strata(strataDoc({ ...BASE_VALUES, shape: 'q4_lite' }))
  expect(selectedText(selectOf(main, 'strata-model-shape'))).toBe('q4_lite')
})

test('98 98c.2: Save sends only the row that changed, with the revision the read gave', async () => {
  const { bff, main } = await strata()
  type(textOf(main, 'strata-model-arch'), 'qwen35moe')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const sent = saves(bff)
  expect(sent, 'one save, to the profile').toHaveLength(1)
  expect(sent[0]!.body).toEqual({
    revision: 'r-strata-m1',
    values: { arch: 'qwen35moe' },
  })
})

test('98 98c.2: a Shape put back to default sends null for its key', async () => {
  const { bff, main } = await strata(
    strataDoc({ ...BASE_VALUES, shape: 'q4_lite' }),
  )
  fireEvent.click(boxOf(main, 'strata-model-shape'))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = saves(bff)[0]!.body as { values: Record<string, unknown> }
  expect(body.values).toEqual({ shape: null })
})

test('98 98c.2: an absent Speculation draft window reads as the default: its box ticked', async () => {
  const { main } = await strata()
  openCard(main, CARDS[1])
  expect(boxOf(main, 'strata-model-spec').checked).toBe(true)
})

test('98 98c.2: a changed sampling number is sent as the text typed', async () => {
  const { bff, main } = await strata(
    strataDoc({ ...BASE_VALUES, temperature: '0.7' }),
  )
  openCard(main, CARDS[2])
  type(textOf(main, 'strata-model-temperature'), '0.9')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = saves(bff)[0]!.body as { values: Record<string, unknown> }
  expect(body.values).toEqual({ temperature: '0.9' })
})

// ── 98c.3: the incomplete notice ────────────────────────────────────────

test('98 98c.3: with the pack unnamed the Notice stands above the first card, with no alert or status role', async () => {
  const { main } = await strata(strataDoc({ native: BASE_VALUES.native }))
  const notice = within(main).getByText(en('strata-model-incomplete'))
  expect(within(main).queryByRole('alert'), 'no alert role').toBeNull()
  expect(
    notice.closest('[role="status"], [role="alert"]'),
    'the Notice carries no status or alert role',
  ).toBeNull()
  expect(
    before(notice, within(main).getByRole('heading', { name: en(CARDS[0]) })),
    'the Notice comes before the first card',
  ).toBe(true)
})

test('98 98c.3: the pack and model file rows carry the required hint line', async () => {
  const { main } = await strata(strataDoc({}))
  for (const key of ['strata-model-pack', 'strata-model-native'] as const) {
    const first = en(`${key}-hint`).split('\n')[0]!
    expect(row(main, key).textContent, `${key} says it is required`).toContain(
      first,
    )
  }
})

test('98 98c.3: the Notice clears as soon as both the pack and the model file are filled', async () => {
  const { main } = await strata(strataDoc({}))
  expect(within(main).getByText(en('strata-model-incomplete'))).toBeTruthy()
  type(textOf(main, 'strata-model-pack'), BASE_VALUES.pack)
  expect(
    within(main).getByText(en('strata-model-incomplete')),
    'still shown with the model file unnamed',
  ).toBeTruthy()
  type(textOf(main, 'strata-model-native'), BASE_VALUES.native)
  expect(within(main).queryByText(en('strata-model-incomplete'))).toBeNull()
})

test('98 98c.3: saving an incomplete profile is allowed: the save is sent, nothing is refused on the client', async () => {
  const { bff, main } = await strata(strataDoc({}))
  type(textOf(main, 'strata-model-arch'), 'qwen35moe')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(saves(bff), 'one save is sent').toHaveLength(1)
})

// ── 98c.4: a refusal keyed to a row ─────────────────────────────────────

test('98 98c.4: a 422 naming a path row shows its text under the row, aria-invalid, focus there, and the draft kept', async () => {
  const { main } = await strata(strataDoc(), {
    modelProfileSave: () =>
      reply(422, {
        key: 'strata-model-key-missing',
        args: ['pack'],
        field: 'pack',
      }),
  })
  const pack = textOf(main, 'strata-model-pack')
  type(textOf(main, 'strata-model-arch'), 'qwen35moe')
  fireEvent.click(saveButton(main))
  const text = en('api-strata-model-key-missing', 'pack')
  await within(row(main, 'strata-model-pack')).findByText(text)
  errorUnder(pack, text)
  expect(document.activeElement).toBe(pack)
  expect(textOf(main, 'strata-model-arch').value, 'the draft stays').toBe(
    'qwen35moe',
  )
})

test('98 98c.4: a 422 on expert-profile-save names the two folders the manager allows, under that row, and keeps the path', async () => {
  const { main } = await strata(strataDoc(), {
    modelProfileSave: () =>
      reply(422, {
        key: 'strata-write-path',
        args: ['expert-profile-save', '/etc/strata/experts.json'],
        field: 'expert-profile-save',
      }),
  })
  const save = textOf(main, 'strata-model-expert-save')
  type(save, '/etc/strata/experts.json')
  fireEvent.click(saveButton(main))
  const text = en(
    'api-strata-write-path',
    'expert-profile-save',
    '/etc/strata/experts.json',
  )
  await within(row(main, 'strata-model-expert-save')).findByText(text)
  errorUnder(save, text)
  expect(document.activeElement).toBe(save)
  expect(text, 'the text names the models folder').toContain('models folder')
  expect(text, 'the text names the state folder').toContain('state folder')
  expect(save.value).toBe('/etc/strata/experts.json')
})

// ── 98c.5: the path rows ────────────────────────────────────────────────

test('98 98c.5: a path row has a visible label, an About toggle, and no browse button', async () => {
  const { main } = await strata(strataDoc({}))
  for (const key of PATH_ROWS) {
    expect(
      within(main).getByRole('textbox', { name: en(key) }),
      `${key} has its labelled field`,
    ).toBeTruthy()
    expect(about(main, key), `${key} has About`).toBeTruthy()
    expect(
      within(row(main, key)).queryByRole('button', { name: /browse/i }),
      `${key} has no browse button`,
    ).toBeNull()
  }
})

test('98 98c.5: a path field takes no autocomplete and no spelling aids', async () => {
  const { main } = await strata(strataDoc({}))
  for (const key of PATH_ROWS) {
    const input = textOf(main, key)
    expect(input.getAttribute('autocomplete'), `${key} autocomplete`).toBe(
      'off',
    )
    expect(input.getAttribute('spellcheck'), `${key} spellcheck`).toBe('false')
  }
})

test('98 98c.5: a path is sent trimmed of spaces and tabs', async () => {
  const { bff, main } = await strata(strataDoc({}))
  type(textOf(main, 'strata-model-pack'), '  /data/packs/qwen \t')
  type(textOf(main, 'strata-model-native'), BASE_VALUES.native)
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = saves(bff)[0]!.body as { values: Record<string, unknown> }
  expect(body.values.pack).toBe('/data/packs/qwen')
})

test('98 98c.5: each path row says in its placeholder what empty means', async () => {
  const { main } = await strata(strataDoc({}))
  for (const key of PATH_ROWS) {
    expect(
      textOf(main, key).getAttribute('placeholder'),
      `${key} placeholder`,
    ).toBe(en(`${key}-placeholder`))
  }
})

test('98 98c.5: the expert profile output row is labelled "Expert profile output"', async () => {
  const { main } = await strata(strataDoc({}))
  expect(
    within(main).getByRole('textbox', { name: 'Expert profile output' }),
  ).toBeTruthy()
})

// ── 98c.6: the numeric rows ─────────────────────────────────────────────

test('98 98c.6 (DB108e.4b): a ticked row draws its default words in a span and no input: the box is the way to it', async () => {
  const { main } = await strata(strataDoc({}))
  openCard(main, CARDS[1])
  expect(boxOf(main, 'strata-model-spec-min-p').checked).toBe(true)
  const r = row(main, 'strata-model-spec-min-p')
  expect(r.querySelector('input[type=text]')).toBeNull()
  expect(r.querySelector('span.default-words')).not.toBeNull()
  fireEvent.click(boxOf(main, 'strata-model-spec-min-p'))
  expect(textOf(main, 'strata-model-spec-min-p').disabled).toBe(false)
})

test('98 98c.6: an unticked share row with text that is not a number shows field-error-share on the client and sends nothing', async () => {
  const { bff, main } = await strata(strataDoc({}))
  openCard(main, CARDS[1])
  untickRow(main, 'strata-model-spec-min-p')
  type(textOf(main, 'strata-model-spec-min-p'), 'abc')
  fireEvent.click(saveButton(main))
  const text = en('field-error-share')
  await within(row(main, 'strata-model-spec-min-p')).findByText(text)
  errorUnder(textOf(main, 'strata-model-spec-min-p'), text)
  expect(saves(bff), 'nothing sent').toHaveLength(0)
})

test('98 98c.6: an unticked decimal row with text that is not a number shows field-error-decimal on the client', async () => {
  const { bff, main } = await strata(
    strataDoc({ ...BASE_VALUES, temperature: '0.7' }),
  )
  openCard(main, CARDS[2])
  type(textOf(main, 'strata-model-temperature'), 'abc')
  fireEvent.click(saveButton(main))
  const text = en('field-error-decimal')
  await within(row(main, 'strata-model-temperature')).findByText(text)
  errorUnder(textOf(main, 'strata-model-temperature'), text)
  expect(saves(bff), 'nothing sent').toHaveLength(0)
})

test('98 98c.6: a decimal comma is read as a point and sent as the point', async () => {
  const { bff, main } = await strata(
    strataDoc({ ...BASE_VALUES, temperature: '0.7' }),
  )
  openCard(main, CARDS[2])
  type(textOf(main, 'strata-model-temperature'), '0,9')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = saves(bff)[0]!.body as { values: Record<string, unknown> }
  expect(body.values).toEqual({ temperature: '0.9' })
})

test('98 98c.6: an unticked whole-number row with text that is not a number shows field-error-number with its range', async () => {
  const { bff, main } = await strata(
    strataDoc({ ...BASE_VALUES, 'top-k': '40' }),
  )
  openCard(main, CARDS[2])
  type(textOf(main, 'strata-model-top-k'), 'abc')
  fireEvent.click(saveButton(main))
  const text = en('field-error-number', '1', '64')
  await within(row(main, 'strata-model-top-k')).findByText(text)
  errorUnder(textOf(main, 'strata-model-top-k'), text)
  expect(saves(bff), 'nothing sent').toHaveLength(0)
})

test('98 98c.6: a ticked number box sends null for its key when a row is put back to its default', async () => {
  const { bff, main } = await strata(
    strataDoc({ ...BASE_VALUES, 'spec-min-p': '0.5' }),
  )
  openCard(main, CARDS[1])
  fireEvent.click(boxOf(main, 'strata-model-spec-min-p'))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = saves(bff)[0]!.body as { values: Record<string, unknown> }
  expect(body.values).toEqual({ 'spec-min-p': null })
})

test('98 98c.6: a 422 on a whole-number row shows its text under that row, aria-invalid, and focuses it', async () => {
  const { main } = await strata(strataDoc({}), {
    modelProfileSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['spec', '0', '1', '8'],
        field: 'spec',
      }),
  })
  openCard(main, CARDS[1])
  untickRow(main, 'strata-model-spec')
  const spec = textOf(main, 'strata-model-spec')
  type(spec, '0')
  fireEvent.click(saveButton(main))
  const text = en('api-not-whole-number-in-range', 'spec', '0', '1', '8')
  await within(row(main, 'strata-model-spec')).findByText(text)
  errorUnder(spec, text)
  expect(document.activeElement).toBe(spec)
})

// ── 98c.6 and 98.10: the engine not installed ───────────────────────────

test('98 98c.10: an engine not installed draws its Notice on the page', async () => {
  const { main } = await strata(
    strataDoc(BASE_VALUES, { engineAvailable: false }),
  )
  expect(
    within(main).getByText(en('model-profile-engine-unavailable', 'Strata')),
  ).toBeTruthy()
})

test('98 98c.10: an engine not installed disables every row of the form', async () => {
  const { main } = await strata(
    strataDoc(
      { ...BASE_VALUES, temperature: '0.7' },
      { engineAvailable: false },
    ),
  )
  openCard(main, CARDS[1])
  openCard(main, CARDS[2])
  for (const key of PATH_ROWS) {
    expect(textOf(main, key).disabled, `${key} is disabled`).toBe(true)
  }
  expect(
    selectOf(main, 'strata-model-shape').disabled,
    'Shape is disabled',
  ).toBe(true)
  expect(
    textOf(main, 'strata-model-temperature').disabled,
    'temperature is disabled',
  ).toBe(true)
  expect(
    boxOf(main, 'strata-model-spec-min-p').disabled,
    'the box is disabled',
  ).toBe(true)
})

test('98 98c.10: an engine not installed draws no Save button, and Delete stays', async () => {
  const { main } = await strata(
    strataDoc(BASE_VALUES, { engineAvailable: false }),
  )
  expect(
    within(main).queryByRole('button', { name: en('save-button') }),
    'no Save button',
  ).toBeNull()
  expect(
    within(main).getByRole('button', { name: en('model-profile-delete') }),
    'Delete stays',
  ).toBeTruthy()
})

// ── 98c.7: the configurations and Delete ────────────────────────────────

test('98 98c.7: the Used by list shows each configuration by its name and links its instance profile', async () => {
  const { main } = await strata(
    strataDoc(BASE_VALUES, {
      usedBy: ['strata-ip'],
      shadows: [
        {
          profile: 'strata-ip',
          profileName: 'strata-ip',
          id: 'ab12cd34',
          name: 'Fast',
          enabled: true,
        },
      ],
    }),
  )
  const section = within(main)
    .getByRole('heading', { name: en('model-profiles-column-used-by') })
    .closest('section')!
  expect(within(section as HTMLElement).getByText('Fast')).toBeTruthy()
  expect(
    section.querySelector(`a[href="${instanceProfileHref('strata-ip')}"]`),
    'the instance profile links to its page',
  ).not.toBeNull()
})

test('98 98c.7: Delete is disabled, with its reason as its description, while a configuration exists', async () => {
  const { main } = await strata(
    strataDoc(BASE_VALUES, {
      usedBy: ['strata-ip'],
      shadows: [
        {
          profile: 'strata-ip',
          profileName: 'strata-ip',
          id: 'ab12cd34',
          name: 'Fast',
          enabled: true,
        },
      ],
    }),
  )
  const del = within(main).getByRole('button', {
    name: en('model-profile-delete'),
  })
  expect(del.getAttribute('aria-disabled'), 'Delete is disabled').toBe('true')
  const described = (del.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent ?? '')
  expect(described, 'the reason is the description').toContain(
    en('model-profile-delete-blocked'),
  )
})

// ── 98c.8: the folding cards ────────────────────────────────────────────

test('98 98c.8: Model files is open and Speculation folded; a card toggle has aria-expanded and opens', async () => {
  const { main } = await strata()
  within(main).getByRole('button', {
    name: en(CARDS[0]),
    expanded: true,
  })
  const spec = within(main).getByRole('button', {
    name: en(CARDS[1]),
    expanded: false,
  })
  fireEvent.click(spec)
  within(main).getByRole('button', { name: en(CARDS[1]), expanded: true })
  for (const key of SPEC_ROWS) {
    expect(row(main, key), `${key} drawn once opened`).toBeTruthy()
  }
})

test('98 98c.8: the Sampling and reasoning card keeps its rows in order, the effort text last', async () => {
  const { main } = await strata()
  fireEvent.click(within(main).getByRole('button', { name: en(CARDS[2]) }))
  for (let i = 1; i < SAMPLING_ROWS.length; i++) {
    expect(
      before(row(main, SAMPLING_ROWS[i - 1]!), row(main, SAMPLING_ROWS[i]!)),
      `${SAMPLING_ROWS[i - 1]} comes before ${SAMPLING_ROWS[i]}`,
    ).toBe(true)
  }
})
