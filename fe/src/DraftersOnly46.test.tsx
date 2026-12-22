// Brief 46 (fe/briefs/46-drafters-only.md), slice 19e-A: the Draft model picker
// lists only the drafters the manager recognises (MTP, DFlash, DSpark, Eagle3),
// from the models folder and Browse. "46.n" is the brief's criterion n. Brief 49
// (CM7e) removed the draft's repo choice from the page, so the pins of the repo
// list are gone with it; the folder's rules stay here.
//
// The texts are the brief's English as literals or through `en()`, which reads
// the EN mirror in test/bff.ts (it carries the 19e-A keys). 46.11 reads
// strings/en_US.json itself, as 40 F.15 does.
//
// Assumptions (named in the report): the folder's drafter rule is read through
// the combobox and Browse, never through a function's name (the brief leaves
// the export's name open); the kept draft's line is described by the draft's
// combobox (46.12); a saved model-draft of the repo is kept as its base name;
// the page's saved values move with a successful save, so the kept row goes
// without a fresh read (46.10), and a fresh read is also answered in case the
// page reads again.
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
import { fieldId } from './ModelProfileCards.tsx'
import strings from './strings/en_US.json'
import {
  MODELS_DIR,
  MODEL_FILES,
  en,
  fakeBff,
  modelProfileDoc,
  queryText,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type HfDrafterRow,
  type ModelFileRow,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const MTP_FOLDER = `${MODELS_DIR}/qwen/Qwen3-27B-mtp-draft.gguf`
const PLAIN_IN = `${MODELS_DIR}/models/plain-model.gguf`
const OTHER = 'other-org/Other-GGUF'
const DFLASH: HfDrafterRow = {
  file: 'gemma-3-1b-it-dflash-draft.gguf',
  kind: 'dflash',
  specType: 'draft-dflash',
  shards: 1,
  size: 250_000_000,
  sha256: 'a'.repeat(40),
}
const T = {
  none: 'None',
  file: 'A model file',
  fromRepo: "From the model's repo",
  browseDraft: 'Browse files for Draft model file',
  titleDraft: 'Choose the draft model file',
  choose: 'Choose',
}
/** The folder without any drafter: the plain models, the projector and the imatrix. */
const WITHOUT_DRAFTERS: ModelFileRow[] = MODEL_FILES.filter(
  (r) => !/(mtp-|dflash-|dspark-|eagle3-)/.test(r.path),
)

/** A folder row of `rel` (under the models folder) of `size` bytes. */
function row(rel: string, size: number): ModelFileRow {
  return {
    path: `${MODELS_DIR}/${rel}`,
    size,
    shards: 1,
    category: rel.includes('/') ? rel.split('/')[0]! : null,
  }
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
  localStorage.clear()
})

type Bff = ReturnType<typeof fakeBff>

async function flush(n = 3) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

/** The page of a profile with `values` (default: a file main model), the Assets card open on arrival. */
async function page(
  values: Record<string, string> = {},
  options: BffOptions = {},
): Promise<{ bff: Bff; main: HTMLElement }> {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({ model: LISTED, ...values }, { revision: 'r1' }),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await waitFor(() =>
    expect(document.getElementById('model-profile-assets-body')).not.toBeNull(),
  )
  await flush()
  return { bff, main }
}

/** The page of a repo main model (`hf-repo` tag held, no file). */
const body = () => document.getElementById('model-profile-assets-body')!
const group = (name: string) => within(body()).getByRole('group', { name })
/** The draft's source picker box (its radios and its combobox or list). */
const draftCombo = () =>
  within(body()).getByRole('combobox', {
    name: 'Draft model file',
  }) as HTMLInputElement
const mmBox = () =>
  within(body()).getByRole('combobox', {
    name: 'MMProj file',
  }) as HTMLInputElement
const draftRadio = (text: string) =>
  within(group('Draft model')).getByRole('radio', {
    name: text,
  }) as HTMLInputElement
const puts = (bff: Bff) => bff.calls.filter((c) => c.method === 'PUT')
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const isClean = (main: HTMLElement) =>
  saveButton(main).getAttribute('aria-disabled') === 'true'
function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The values the one PUT sent. */
function sentValues(bff: Bff): Record<string, unknown> {
  expect(puts(bff), 'one save').toHaveLength(1)
  return (puts(bff)[0]!.body as { values: Record<string, unknown> }).values
}

/** An empty value or a null removes the key (38 K.4). */
const emptied = (values: Record<string, unknown>, key: string) => {
  expect(key in values, `${key} is sent`).toBe(true)
  expect([null, ''], `${key} is empty`).toContain(values[key])
}

/** The text of the lines the element's aria-describedby names, joined. */
const described = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' | ')

/** The option names of the draft's combobox, opened by the arrow key. */
async function draftOptionNames(): Promise<string[]> {
  const box = draftCombo()
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  const options = await within(body()).findAllByRole('option')
  return options.map((o) => o.textContent ?? '')
}

/** Picks the combobox option whose name holds `text`. */
async function pickIn(box: HTMLInputElement, text: string) {
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  const option = await within(body()).findByRole('option', {
    name: new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')),
  })
  fireEvent.click(option)
}

/** The draft's Repo file list; the test fails while it is not on the page. */
function openCards(main: HTMLElement) {
  for (const b of main.querySelectorAll<HTMLElement>(
    '.card h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(b)
}

const controlOf = (key: string): HTMLInputElement => {
  const el = document.getElementById(`${fieldId(key)}-control`)
  expect(el, `#${fieldId(key)}-control`).not.toBeNull()
  return el as HTMLInputElement
}

/** Browse on the draft: the button pressed, the dialog found by its title. */
async function openDraftBrowse() {
  press(within(body()).getByRole('button', { name: T.browseDraft }))
  return screen.findByRole('dialog', { name: T.titleDraft })
}
const statusOf = (d: HTMLElement) =>
  d.querySelector('[role="status"]') as HTMLElement

// ── 46.1 ────────────────────────────────────────────────────────────────────

test('46.1: the draft combobox of the folder offers the four drafter names and no plain model, projector or imatrix', async () => {
  await page({ 'spec-type': '' })
  press(draftRadio(T.file))
  const text = (await draftOptionNames()).join('|')
  for (const drafter of [
    'Qwen3-27B-mtp-draft',
    'Swift-Flash-Next-eagle3-f16',
    'Swift-Flash-Next-dflash-f16',
    'Swift-Flash-Next-dspark-f16',
  ])
    expect(text, `${drafter} is offered`).toContain(drafter)
  for (const hidden of [
    'gemma-3-12b',
    'tiny-openai',
    'plain-model',
    'Qwen3-27B-Q8_0',
    'imatrix',
  ])
    expect(text, `${hidden} is not offered`).not.toContain(hidden)
})

test('46.1: a drafter marker is matched with its case kept: a name with MTP- in capitals is not offered, mtp- is', async () => {
  await page(
    { 'spec-type': '' },
    {
      modelFiles: [
        row('qwen/Qwen3-27B-MTP-draft.gguf', 1_000_000_000),
        row('qwen/Qwen3-27B-mtp-draft.gguf', 1_000_000_000),
      ],
    },
  )
  press(draftRadio(T.file))
  const names = (await draftOptionNames()).join('|')
  expect(names).toContain('Qwen3-27B-mtp-draft')
  expect(names, 'the capitals name is not a drafter').not.toContain('MTP-draft')
})

test('46.1 (guard): the main model picker still hides the drafters of the folder', async () => {
  const { main } = await page()
  const box = within(main).getByRole('combobox', {
    name: 'Model file',
  }) as HTMLInputElement
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  const names = (await within(main).findAllByRole('option'))
    .map((o) => o.textContent ?? '')
    .join('|')
  expect(names).toContain('Qwen3-27B-Q8_0')
  expect(names, 'no drafter for the main model').not.toContain('mtp-draft')
})

// ── 46.3 ────────────────────────────────────────────────────────────────────

// ── 46.4 ────────────────────────────────────────────────────────────────────

test('46.4: a folder with no drafter and nothing typed reads model-files-no-drafter in the polite status, never model-files-no-match', async () => {
  await page({ 'spec-type': '' }, { modelFiles: WITHOUT_DRAFTERS })
  press(draftRadio(T.file))
  const line = await waitFor(() => {
    const el = queryText(body(), en('model-files-no-drafter'))
    expect(el, 'the folder line').not.toBeNull()
    return el!
  })
  expect(line.closest('[role="status"]'), 'a polite status').not.toBeNull()
  expect(queryText(body(), en('model-files-no-match'))).toBeNull()
})

test('46.4: a typed text that matches only plain models reads model-files-no-match, the drafter count is never shown', async () => {
  await page({ 'spec-type': '' })
  press(draftRadio(T.file))
  fireEvent.change(draftCombo(), { target: { value: 'tiny' } })
  await waitFor(() =>
    expect(
      queryText(body(), en('model-files-no-match')),
      'no match',
    ).not.toBeNull(),
  )
  expect(queryText(body(), en('model-files-count-one'))).toBeNull()
})

// ── 46.5 ────────────────────────────────────────────────────────────────────

test('46.5: Browse on the draft of a folder with no drafter says browse-none-drafter in the dialog', async () => {
  await page({ 'spec-type': '' }, { modelFiles: WITHOUT_DRAFTERS })
  press(draftRadio(T.file))
  const d = await openDraftBrowse()
  await waitFor(() =>
    expect(statusOf(d).textContent).toContain(en('browse-none-drafter')),
  )
})

// ── 46.6 ────────────────────────────────────────────────────────────────────

test('46.6: a folder drafter picked on the draft saves model-draft and spec-type with its draft entry replaced and the n-gram entry kept after it', async () => {
  const { bff, main } = await page({ 'spec-type': 'draft-simple,ngram-mod' })
  press(draftRadio(T.file))
  await pickIn(draftCombo(), 'mtp-draft')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-draft']).toBe(MTP_FOLDER)
  expect(values['spec-type']).toBe('draft-mtp,ngram-mod')
})

test('46.6: the kind of a folder drafter with two markers is the first in mtp, dflash, dspark, eagle3 order, so its spec-type reads draft-dflash', async () => {
  const { bff, main } = await page(
    { 'spec-type': 'ngram-mod' },
    {
      modelFiles: [row('swift/Swift-Both-eagle3-dflash-f16.gguf', 900_000_000)],
    },
  )
  press(draftRadio(T.file))
  await pickIn(draftCombo(), 'Both-eagle3')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sentValues(bff)['spec-type']).toBe('draft-dflash,ngram-mod')
})

test('46.6: a folder drafter whose draft entry is already held sends no spec-type, the value being the same', async () => {
  const { bff, main } = await page({ 'spec-type': 'draft-mtp,ngram-mod' })
  press(draftRadio(T.file))
  await pickIn(draftCombo(), 'mtp-draft')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect('spec-type' in sentValues(bff), 'spec-type not sent').toBe(false)
})

// ── 46.7 ────────────────────────────────────────────────────────────────────

test('46.7: None on a held folder drafter drops its draft entry and its model-draft, the n-gram entry kept', async () => {
  const { bff, main } = await page({
    'model-draft': MTP_FOLDER,
    'spec-type': 'draft-mtp,ngram-mod',
  })
  press(draftRadio(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['spec-type']).toBe('ngram-mod')
  emptied(values, 'model-draft')
})

test('46.7: None on a held plain draft drops its draft-simple entry too, since it is a draft-* entry', async () => {
  const { bff, main } = await page({
    'model-draft': PLAIN_IN,
    'spec-type': 'draft-simple,ngram-mod',
  })
  press(draftRadio(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sentValues(bff)['spec-type']).toBe('ngram-mod')
})

test('46.7: None on a held drafter of another repo drops its draft entry, and with nothing left sends spec-type empty', async () => {
  const { bff, main } = await page({
    'hf-repo-draft': OTHER,
    'model-draft': DFLASH.file,
    'spec-type': 'draft-dflash',
  })
  press(draftRadio(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect([null, ''], 'spec-type left empty').toContain(values['spec-type'])
  emptied(values, 'hf-repo-draft')
  emptied(values, 'model-draft')
})

test('46.7 (guard): None with no held draft sends no spec-type, the page holding no draft entry to drop', async () => {
  const { bff, main } = await page({ 'spec-type': 'ngram-mod' })
  openCards(main)
  // 108e.4b: a ticked Temperature shows words, no input: untick first.
  fireEvent.click(document.getElementById('model-profile-temperature-box')!)
  fireEvent.change(controlOf('temperature'), { target: { value: '0.5' } })
  press(draftRadio(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values.temp).toBe('0.5')
  expect('spec-type' in values, 'spec-type not sent').toBe(false)
})

// ── 46.8 ────────────────────────────────────────────────────────────────────

test('46.8: a held draft-simple is shown as it is in the Drafter row, the page not rewriting it', async () => {
  await page({ 'model-draft': PLAIN_IN, 'spec-type': 'draft-simple' })
  const dt = [...body().querySelectorAll('dt')].find(
    (d) => d.textContent === en('model-profile-drafter'),
  )
  expect(dt!.nextElementSibling?.textContent).toBe('draft-simple')
})

test('46.8 (guard): a projector pick on a page holding no draft entry sends no spec-type, so the page never writes draft-simple', async () => {
  const { bff, main } = await page({ 'spec-type': 'ngram-mod' })
  press(within(body()).getByRole('radio', { name: 'A projector file' }))
  await pickIn(mmBox(), 'Qwen3-27B-Q8_0-mmproj')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect('spec-type' in sentValues(bff), 'spec-type not sent').toBe(false)
})

// ── 46.9 ────────────────────────────────────────────────────────────────────

test('46.9: a saved plain draft inside the folder is checked with its path, draft-plain-kept under the box with its base name, and the page clean', async () => {
  const { main } = await page({ 'model-draft': PLAIN_IN, 'spec-type': '' })
  expect(draftRadio(T.file).checked, 'A model file checked').toBe(true)
  expect(draftCombo().value).toBe(PLAIN_IN)
  const line = en('draft-plain-kept', 'plain-model.gguf')
  expect(queryText(body(), line), 'the kept line').not.toBeNull()
  expect(described(draftCombo()), 'the box names the line').toContain(line)
  expect(isClean(main), 'no changed mark').toBe(true)
})

// ── 46.10 ───────────────────────────────────────────────────────────────────

// ── 46.11 ───────────────────────────────────────────────────────────────────

test('46.11: en_US.json holds the 19e-A texts of brief 46 section A that brief 49 keeps, and the retired keys are gone', () => {
  const file = strings as Record<string, string | undefined>
  const TEXTS: Record<string, string> = {
    'model-files-no-drafter':
      'No drafter in the models folder: llama.cpp knows one by mtp-, dflash-, dspark- or eagle3- in its file name.',
    'browse-none-drafter':
      'No drafter in the models folder: llama.cpp knows one by mtp-, dflash-, dspark- or eagle3- in its file name.',
    'draft-plain-kept':
      'Kept as saved: {0} is a plain model, not a drafter, and this page no longer offers one. It still loads; pick a drafter or None to change it.',
    'model-profile-speculative-intro':
      // AMENDED by 74 NP.6: the drafter list and "In use" are gone.
      'Draft model applies to the drafter picked in Assets. An n-gram drafter drafts from the context, needs no draft model and can run beside one: tick it to run it and show its settings; unticked, they are hidden and saved as they are.',
  }
  for (const [key, text] of Object.entries(TEXTS))
    expect(file[key], `strings/en_US.json ${key}`).toBe(text)
  for (const gone of ['draft-repo-main', 'draft-repo-model-row-file'])
    expect(file[gone], `${gone} is retired`).toBeUndefined()
})
