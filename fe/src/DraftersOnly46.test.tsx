// Brief 46 (fe/briefs/46-drafters-only.md), slice 19e-A: the Draft model picker
// lists only the drafters the manager recognises (MTP, DFlash, DSpark, Eagle3),
// from the model's repo and from the models folder and Browse. "46.n" is the
// brief's criterion n; this file pins 46.1 and 46.3 to 46.12. 46.2 (the list
// holds drafters only) and 46.5's missing Show every .gguf file are pinned by
// the amended pins in SameRepo40b, DraftRows42 and FilePickers38F, which are
// listed in the report.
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
import { fileSize } from './ModelSource.tsx'
import strings from './strings/en_US.json'
import {
  HF_FILES,
  HF_REPO,
  MODELS_DIR,
  MODEL_FILES,
  en,
  fakeBff,
  hfFilesBody,
  modelProfileDoc,
  queryText,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type HfDrafterRow,
  type HfFileRow,
  type ModelFileRow,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const HF_VALUE = `${HF_REPO}:Q4_K_M`
const DRAFTER = 'gemma-3-1b-it-mtp-draft.gguf'
const MTP_FOLDER = `${MODELS_DIR}/qwen/Qwen3-27B-mtp-draft.gguf`
const PLAIN_IN = `${MODELS_DIR}/models/plain-model.gguf`
const PLAIN_REPO = 'gemma-3-1b-it-Q3_K_S.gguf'
const PLAIN_LISTED = 'gemma-3-1b-it-Q4_K_S.gguf'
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
const repo = (values: Record<string, string> = {}, options: BffOptions = {}) =>
  page({ model: '', 'hf-repo': HF_VALUE, ...values }, options)

/** The listing answer: `rows` and `extra` replace the default members. */
const listing = (
  rows: HfFileRow[] = HF_FILES,
  extra: Record<string, unknown> = {},
): BffOptions => ({ hfFiles: () => reply(200, hfFilesBody(rows, extra)) })

/** GET answers in order, the last one repeated (41 F1.1's helper). */
function reads(...answers: Array<() => Response | Promise<Response>>) {
  let n = 0
  return () => {
    const answer = answers[Math.min(n, answers.length - 1)]!
    n += 1
    return answer()
  }
}

const body = () => document.getElementById('model-profile-assets-body')!
const group = (name: string) => within(body()).getByRole('group', { name })
/** The draft's source picker box (its radios and its combobox or list). */
const draftBox = () =>
  group('Draft model').closest('.source-picker') as HTMLElement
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
const labelOf = (r: HTMLInputElement) =>
  r.labels?.[0]?.textContent?.trim() ?? ''
const rowName = (label: string) => label.split(', ')[0]!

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
function draftList(): HTMLElement {
  const el = within(body()).queryByRole('group', {
    name: 'Draft model Repo file',
  })
  expect(el, 'the draft Repo file list').not.toBeNull()
  return el as HTMLElement
}
const draftRows = () =>
  within(draftList()).getAllByRole('radio') as HTMLInputElement[]

/** The draft row whose label starts with `prefix`, once it is listed. */
async function draftRowOf(prefix: string): Promise<HTMLInputElement> {
  return waitFor(() => {
    const el = draftRows().find((r) => labelOf(r).startsWith(prefix))
    expect(el, `a draft row ${prefix}`).toBeDefined()
    return el!
  })
}
async function pickDraftRow(prefix: string): Promise<HTMLInputElement> {
  const el = await draftRowOf(prefix)
  press(el)
  return el
}

const drafterName = (file: string) => `MTP drafter: ${file}`
const model = (tag: string) => en('draft-repo-model-row', tag)

/** Opens every collapsed card of the page, as a visitor does to reach its fields. */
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

test("46.3: From the model's repo with no drafter shows draft-repo-empty with the repo id under the draft choice", async () => {
  await repo({}, listing(HF_FILES, { drafters: [] }))
  press(draftRadio(T.fromRepo))
  await waitFor(() =>
    expect(
      queryText(draftBox(), en('draft-repo-empty', HF_REPO)),
      'the empty line',
    ).not.toBeNull(),
  )
})

test("46.3: Save with From the model's repo checked and no drafter refuses with field-error-no-drafter, sends nothing, focuses the choice and names the error on the group", async () => {
  const { bff, main } = await repo(
    { 'spec-type': '' },
    listing(HF_FILES, { drafters: [] }),
  )
  press(draftRadio(T.fromRepo))
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(
      queryText(draftBox(), en('field-error-no-drafter')),
      'the error',
    ).not.toBeNull(),
  )
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  expect(document.activeElement).toBe(draftRadio(T.fromRepo))
  expect(
    described(group('Draft model')),
    'the group names the error',
  ).toContain(en('field-error-no-drafter'))
})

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
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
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

test('46.10: a saved plain model of the repo is the last row of the list, checked, as Model: <file> with the kept note', async () => {
  await repo(
    { 'hf-repo-draft': HF_REPO, 'model-draft': PLAIN_REPO, 'spec-type': '' },
    listing(),
  )
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  const last = draftRows()[draftRows().length - 1]!
  expect(labelOf(last)).toBe(
    `${model(PLAIN_REPO)}, ${en('draft-repo-kept-row')}`,
  )
  expect(last.type, 'a real radio').toBe('radio')
  expect(last.checked, 'checked').toBe(true)
})

test('46.10: a saved plain model listed in the repo names its tag and size on the kept row', async () => {
  await repo(
    { 'hf-repo-draft': HF_REPO, 'model-draft': PLAIN_LISTED, 'spec-type': '' },
    listing(),
  )
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  const last = draftRows()[draftRows().length - 1]!
  expect(labelOf(last)).toBe(
    `${model('Q4_K_S')}, ${fileSize(2_200_000_000)}, ${en('draft-repo-kept-row')}`,
  )
  expect(last.checked).toBe(true)
})

test('46.10: picking a drafter leaves the kept row listed and unchecked; clicking it checks it again, and the page is clean', async () => {
  const { main } = await repo(
    { 'hf-repo-draft': HF_REPO, 'model-draft': PLAIN_REPO, 'spec-type': '' },
    listing(),
  )
  await pickDraftRow(drafterName(DRAFTER))
  const kept = draftRows()[draftRows().length - 1]!
  expect(rowName(labelOf(kept)), 'the kept row stays listed').toBe(
    model(PLAIN_REPO),
  )
  expect(kept.checked, 'unchecked after the drafter pick').toBe(false)
  press(kept)
  expect(kept.checked, 'checked again').toBe(true)
  expect(isClean(main), 'nothing to save').toBe(true)
})

test('46.10: a save that replaced the kept file removes its row', async () => {
  const drafted = {
    'hf-repo-draft': HF_REPO,
    'model-draft': DRAFTER,
    'spec-type': 'draft-mtp',
  }
  const { bff, main } = await repo(
    { 'hf-repo-draft': HF_REPO, 'model-draft': PLAIN_REPO, 'spec-type': '' },
    {
      ...listing(),
      // A fresh read after the save holds the drafter; the page's own
      // baseline moving with the save is the same answer.
      modelProfile: reads(
        () =>
          reply(
            200,
            modelProfileDoc(
              {
                model: '',
                'hf-repo': HF_VALUE,
                'hf-repo-draft': HF_REPO,
                'model-draft': PLAIN_REPO,
                'spec-type': '',
              },
              { revision: 'r1' },
            ),
          ),
        () =>
          reply(
            200,
            modelProfileDoc(
              { model: '', 'hf-repo': HF_VALUE, ...drafted },
              { revision: 'r2' },
            ),
          ),
      ),
    },
  )
  // The precondition: the kept row is listed before the save replaces it.
  await waitFor(() =>
    expect(
      draftRows().some((r) => labelOf(r).startsWith(model(PLAIN_REPO))),
      'the kept row before the save',
    ).toBe(true),
  )
  await pickDraftRow(drafterName(DRAFTER))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await waitFor(() =>
    expect(
      draftRows().some((r) => labelOf(r).startsWith(model(PLAIN_REPO))),
      'no kept row after the save',
    ).toBe(false),
  )
})

// ── 46.11 ───────────────────────────────────────────────────────────────────

test('46.11: en_US.json holds the 19e-A texts of brief 46 section A, and the retired keys are gone', () => {
  const file = strings as Record<string, string | undefined>
  const TEXTS: Record<string, string> = {
    'draft-repo-empty': '{0} has no drafter (MTP, DFlash, DSpark or Eagle3).',
    'field-error-no-drafter':
      'There is no drafter to pick here: choose None or another source.',
    'model-files-no-drafter':
      'No drafter in the models folder: llama.cpp knows one by mtp-, dflash-, dspark- or eagle3- in its file name.',
    'browse-none-drafter':
      'No drafter in the models folder: llama.cpp knows one by mtp-, dflash-, dspark- or eagle3- in its file name.',
    'draft-plain-kept':
      'Kept as saved: {0} is a plain model, not a drafter, and this page no longer offers one. It still loads; pick a drafter or None to change it.',
    'draft-repo-kept-row': 'kept as saved, a plain model, not a drafter',
    'draft-repo-model-row': 'Model: {0}',
    'api-model-profile-draft-is-model':
      '{0} is the main model itself, so it cannot be its own draft. Pick a drafter.',
    'model-profile-speculative-intro':
      'Draft model applies to the drafter picked in Assets (draft-mtp, draft-dflash, draft-dspark, draft-eagle3). An n-gram drafter drafts from the text already in the context, needs no draft model and can run beside one: tick In use to run it and show its settings; unticked, they are hidden, stay in the file and are saved as they are.',
  }
  for (const [key, text] of Object.entries(TEXTS))
    expect(file[key], `strings/en_US.json ${key}`).toBe(text)
  for (const gone of ['draft-repo-main', 'draft-repo-model-row-file'])
    expect(file[gone], `${gone} is retired`).toBeUndefined()
})

// ── 46.12 ───────────────────────────────────────────────────────────────────

test("46.12: choosing From the model's repo moves no focus: the focus stays where it was", async () => {
  const { main } = await repo({ 'spec-type': '' })
  saveButton(main).focus()
  fireEvent.click(draftRadio(T.fromRepo))
  await flush()
  expect(document.activeElement).toBe(saveButton(main))
})

// ── 19e-A review defects (D1 to D3) ─────────────────────────────────────────

test("46.3: From the model's repo on a repo main model whose saved draft is a local plain file adds no kept row and shows draft-repo-empty (19e-A review D1)", async () => {
  await repo(
    { 'model-draft': PLAIN_IN, 'spec-type': '' },
    listing(HF_FILES, { drafters: [] }),
  )
  press(draftRadio(T.fromRepo))
  await waitFor(() =>
    expect(
      queryText(draftBox(), en('draft-repo-empty', HF_REPO)),
      'the empty line',
    ).not.toBeNull(),
  )
  expect(
    within(body()).queryAllByText(en('draft-repo-kept-row'), { exact: false }),
    'no kept row',
  ).toHaveLength(0)
})

test("46.3: Save with From the model's repo checked over a local plain draft and no drafter refuses with field-error-no-drafter and sends nothing (19e-A review D1)", async () => {
  const { bff, main } = await repo(
    { 'model-draft': PLAIN_IN, 'spec-type': '' },
    listing(HF_FILES, { drafters: [] }),
  )
  press(draftRadio(T.fromRepo))
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(
      queryText(draftBox(), en('field-error-no-drafter')),
      'the error',
    ).not.toBeNull(),
  )
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test("46.12: the draft-repo-empty line has an id, and the Draft model group's aria-describedby names it (19e-A review D2)", async () => {
  await repo({ 'spec-type': '' }, listing(HF_FILES, { drafters: [] }))
  press(draftRadio(T.fromRepo))
  await waitFor(() =>
    expect(
      queryText(draftBox(), en('draft-repo-empty', HF_REPO)),
      'the empty line',
    ).not.toBeNull(),
  )
  const line = queryText(draftBox(), en('draft-repo-empty', HF_REPO))!
  expect(line.id, 'the line has an id').not.toBe('')
  expect(described(group('Draft model')), 'the group names the line').toContain(
    en('draft-repo-empty', HF_REPO),
  )
})

test('46.9: a saved repo plain draft switched to A model file shows no draft-plain-kept note, the note being for a saved file only (19e-A review D3)', async () => {
  await repo(
    { 'hf-repo-draft': HF_REPO, 'model-draft': PLAIN_REPO, 'spec-type': '' },
    listing(),
  )
  expect(draftRadio(T.fromRepo).checked, "From the model's repo first").toBe(
    true,
  )
  press(draftRadio(T.file))
  expect(
    queryText(body(), en('draft-plain-kept', PLAIN_REPO)),
    'no kept note for a repo draft',
  ).toBeNull()
})
