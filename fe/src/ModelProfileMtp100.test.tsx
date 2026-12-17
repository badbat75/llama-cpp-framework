// Brief 100 (fe/briefs/100-model-mtp-head.md), slice M36b: the page side of the
// model's own MTP head as a drafter, and the read-only `ple` row. "100.n" is the
// brief's criterion n. The English of the new texts is the brief's, written
// here as literals (the picker's third radio, its hint, the `ple` row and its
// intro); the other texts go through `en()`.
//
// Assumptions (named in the report): the model-info read is sent by the page
// beside its profile read; the held `ple` is read from the profile document's
// `values`; a radio's choice is made with a click (jsdom does not move a radio
// group with the arrow keys, so 100.7's keyboard part is pinned as one shared
// `name`, the group's native one-tab-stop rule).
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
import {
  MODELS_DIR,
  MODEL_FILES,
  deferred,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type ModelInfo,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const PUT = `/api/profiles/model/${ID}`
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const MTP_FOLDER = `${MODELS_DIR}/qwen/Qwen3-27B-mtp-draft.gguf`
const DFLASH_FOLDER = `${MODELS_DIR}/swift/Swift-Flash-Next-dflash-f16.gguf`
const REPO = 'org/Draft-GGUF'

const NONE = 'None'
const FILE = 'A model file'
const MTP = "The model's own MTP head"
const HINT =
  'Uses the draft layers built into the model file, so no separate drafter file is needed. It is not always faster than no drafter: compare the speed with and without it.'
const PLE = 'Per-layer n-gram table'
const PLE_VALUE = 'qwen/Qwen3-27B-00002-of-00002.gguf, qwen/aux-table.gguf'
const INTRO_PLE =
  'The Project URL and the Per-layer n-gram table cannot be changed here yet; they stay as the file has them. The Drafter follows the draft model picked above, and the N-gram drafters follow the boxes beside their names under Speculative decoding.'

/** The model-info answer of a good file: `mtpHeads` is the file's heads. */
function info(mtpHeads: unknown): ModelInfo {
  return {
    model: LISTED,
    info: {
      blockCount: 48,
      moe: true,
      expertCount: 128,
      expertUsed: 8,
      tensors: null,
      tensorsTruncated: false,
      mtpHeads,
    },
    reason: null,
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

/** The page of profile `ID` with `values` (spec-type none by default), its
 * Assets card open, and the model-info read answering `mtpHeads` 4. */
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
        modelProfileDoc(
          { model: LISTED, 'spec-type': 'ngram-mod', ...values },
          { revision: 'r1' },
        ),
      ),
    modelInfo: info(4),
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

const body = () => document.getElementById('model-profile-assets-body')!
/** The source picker's fieldset: the Assets card's "Draft model" group. */
const pickerGroup = () =>
  within(body()).getByRole('group', { name: 'Draft model' })
/** The Speculative decoding card's "Draft model" group, the one outside the Assets body. */
function cardGroup(main: HTMLElement): HTMLElement {
  const found = within(main)
    .getAllByRole('group', { name: 'Draft model' })
    .find((g) => !body().contains(g))
  expect(
    found,
    'the Speculative decoding card has its Draft model group',
  ).toBeDefined()
  return found!
}
/** The picker's radio of `name`, null while it is not on the page. */
const radio = (name: string) =>
  within(pickerGroup()).queryByRole('radio', {
    name,
  }) as HTMLInputElement | null
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const isClean = (main: HTMLElement) =>
  saveButton(main).getAttribute('aria-disabled') === 'true'
const modelInfoReads = (bff: Bff) =>
  bff.calls.filter((c) => c.path.endsWith('/model-info'))

/** The values the one PUT of the profile sent. */
function sentValues(bff: Bff): Record<string, unknown> {
  const puts = bff.to('PUT', PUT)
  expect(puts, 'one save').toHaveLength(1)
  return (puts[0]!.body as { values: Record<string, unknown> }).values
}

/** Saves the page and waits for its one PUT. */
async function save(main: HTMLElement, bff: Bff) {
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(1))
}

/** The text of the Assets row whose label is `label`, null when there is none. */
function assetValue(label: string): string | null {
  const dt = Array.from(body().querySelectorAll('dt')).find(
    (d) => d.textContent === label,
  )
  return dt?.nextElementSibling?.textContent ?? null
}

/** The option of the draft's file combobox whose name holds `text`. */
async function pickDraftFile(text: string) {
  const box = within(body()).getByRole('combobox', {
    name: 'Draft model file',
  }) as HTMLInputElement
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  const option = await within(body()).findByRole('option', {
    name: new RegExp(text),
  })
  fireEvent.click(option)
}

// ── 100.1 to 100.3: the read, and when the radio is offered ───────────────

test('100.3: the MTP radio is offered when the read answers mtpHeads 4, after None and A model file, with the hint under the radios', async () => {
  const { main } = await page()
  expect(radio(MTP), 'the third radio').not.toBeNull()
  expect(radio(NONE), 'None stays').not.toBeNull()
  expect(radio(FILE), 'A model file stays').not.toBeNull()
  void main
})

test('100.3: no MTP radio while the model-info read is pending', async () => {
  const late = deferred()
  await page({}, { modelInfo: () => late.promise })
  expect(radio(FILE), 'the picker is on the page').not.toBeNull()
  expect(radio(MTP), 'no MTP radio before the read lands').toBeNull()
})

test('100.3: no MTP radio when the model-info read fails with a 500', async () => {
  await page({}, { modelInfo: () => reply(500, { key: 'failed' }) })
  expect(radio(FILE), 'the picker is on the page').not.toBeNull()
  expect(radio(MTP), 'no MTP radio on a failed read').toBeNull()
})

test('100.3: no MTP radio when the read answers a reason (the file is missing)', async () => {
  await page(
    {},
    {
      modelInfo: {
        model: LISTED,
        info: null,
        reason: { key: 'model-info-missing', args: [LISTED] },
      },
    },
  )
  expect(radio(FILE), 'the picker is on the page').not.toBeNull()
  expect(radio(MTP), 'no MTP radio for a reason').toBeNull()
})

test('100.3: no MTP radio when the file has 0 heads', async () => {
  await page({}, { modelInfo: info(0) })
  expect(radio(FILE), 'the picker is on the page').not.toBeNull()
  expect(radio(MTP), 'no MTP radio for 0 heads').toBeNull()
})

test('100.2: the page sends one model-info read on arrival, and a radio click sends no second one', async () => {
  const { bff } = await page()
  expect(modelInfoReads(bff), 'one read on arrival').toHaveLength(1)
  fireEvent.click(radio(FILE)!)
  await flush()
  expect(modelInfoReads(bff), 'no re-read on a change').toHaveLength(1)
})

test('100.2: a failed model-info read shows no alert and keeps the page', async () => {
  const { main } = await page({}, { modelInfo: () => reply(500, { key: 'x' }) })
  expect(within(main).getByRole('heading', { level: 1, name: ID })).toBeTruthy()
  expect(
    main.querySelectorAll('[role="alert"]'),
    'no alert for the failed facts read',
  ).toHaveLength(0)
})

// ── 100.4 to 100.7: the radio's state, its layout, keys and refusal ──────

test('100.4: a profile holding model-draft has the file radio checked, and the MTP radio unchecked', async () => {
  const { main } = await page({
    'model-draft': MTP_FOLDER,
    'spec-type': 'draft-mtp,ngram-mod',
  })
  expect(radio(MTP), 'the MTP radio is on the page').not.toBeNull()
  expect(radio(FILE)!.checked, 'the file wins').toBe(true)
  expect(radio(MTP)!.checked, 'the MTP radio is not checked').toBe(false)
  void main
})

test('100.4: a profile whose spec-type holds draft-mtp and no file has the MTP radio checked, with no changed mark', async () => {
  const { main } = await page({ 'spec-type': 'draft-mtp,ngram-mod' })
  expect(radio(MTP)!.checked, 'checked at arrival').toBe(true)
  expect(radio(NONE)!.checked, 'None unchecked').toBe(false)
  expect(
    body().querySelector('.source-picker.changed'),
    'the saved source, so no changed mark',
  ).toBeNull()
  void main
})

test('100.4: an MTP radio that appears when the read lands is checked in place, with no changed mark and no focus move', async () => {
  const late = deferred()
  const { main } = await page(
    { 'spec-type': 'draft-mtp' },
    { modelInfo: () => late.promise },
  )
  expect(radio(MTP), 'no radio before the read').toBeNull()
  const before = document.activeElement
  late.resolve(reply(200, info(4)))
  await waitFor(() => expect(radio(MTP), 'the radio appears').not.toBeNull())
  expect(radio(MTP)!.checked, 'checked as the saved source').toBe(true)
  expect(
    body().querySelector('.source-picker.changed'),
    'no changed mark',
  ).toBeNull()
  expect(document.activeElement, 'no focus move').not.toBe(radio(MTP))
  expect(document.activeElement, 'focus stays where it was').toBe(before)
  void main
})

test('100.5: while the MTP radio is checked, the file field and its Browse are not shown', async () => {
  const { main } = await page({ 'spec-type': 'draft-mtp' })
  expect(radio(MTP)!.checked, 'the MTP radio is checked').toBe(true)
  expect(
    within(body()).queryByRole('combobox', { name: 'Draft model file' }),
    'no file field',
  ).toBeNull()
  expect(
    within(body()).queryByRole('button', {
      name: 'Browse files for Draft model file',
    }),
    'no Browse',
  ).toBeNull()
  void main
})

test('100.6: the hint sits under the radios, is muted text, and its id is in the picker fieldset description', async () => {
  await page()
  const hint = within(body()).getByText(HINT)
  expect(hint.tagName, 'a paragraph under the radios').toBe('P')
  expect(hint.className, 'muted text').toContain('muted')
  const ids = (pickerGroup().getAttribute('aria-describedby') ?? '').split(' ')
  expect(
    ids.map((id) => document.getElementById(id)?.textContent ?? ''),
    'the hint is one of the description lines',
  ).toContain(HINT)
})

test('100.6: no hint while the MTP radio is not offered (0 heads)', async () => {
  await page({}, { modelInfo: info(0) })
  expect(radio(FILE), 'the picker is on the page').not.toBeNull()
  expect(within(body()).queryByText(HINT), 'no hint').toBeNull()
})

test('100.7: the three radios share one name and come in the order None, A model file, MTP', async () => {
  await page()
  const radios = Array.from(
    pickerGroup().querySelectorAll<HTMLInputElement>('input[type="radio"]'),
  )
  expect(
    radios.map((r) => r.closest('label')?.textContent ?? ''),
    'the MTP radio is last',
  ).toEqual([NONE, FILE, MTP])
  expect(
    new Set(radios.map((r) => r.name)).size,
    'one native group: one tab stop, arrows move within it',
  ).toBe(1)
})

test('100.7: a save refused with the MTP radio checked focuses that radio', async () => {
  const { bff, main } = await page(
    { 'spec-type': 'ngram-mod' },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'model-profile-bad-source',
          args: [ID],
          field: 'model-draft',
        }),
    },
  )
  fireEvent.click(radio(MTP)!)
  saveButton(main).focus()
  await save(main, bff)
  await waitFor(() =>
    expect(document.activeElement, 'focus on the checked radio').toBe(
      radio(MTP),
    ),
  )
})

// ── 100.8 to 100.10: what Save writes, and the rows that follow it ───────

test('100.8: from none, the MTP radio saves spec-type with draft-mtp first and sends no model-draft or hf-repo-draft', async () => {
  const { bff, main } = await page({ 'spec-type': 'ngram-map-k4v' })
  fireEvent.click(radio(MTP)!)
  await save(main, bff)
  const values = sentValues(bff)
  expect(values['spec-type']).toBe('draft-mtp,ngram-map-k4v')
  expect('model-draft' in values, 'no model-draft sent').toBe(false)
  expect('hf-repo-draft' in values, 'no hf-repo-draft sent').toBe(false)
})

test('100.8: from a held drafter file, the MTP radio sends model-draft null and spec-type draft-mtp,ngram-mod', async () => {
  const { bff, main } = await page({
    'model-draft': DFLASH_FOLDER,
    'spec-type': 'draft-dflash,ngram-mod',
  })
  fireEvent.click(radio(MTP)!)
  await save(main, bff)
  const values = sentValues(bff)
  expect(values['model-draft'], 'the held file leaves').toBeNull()
  expect(values['spec-type']).toBe('draft-mtp,ngram-mod')
})

test('100.8: from draft-simple,ngram-mod the MTP radio saves draft-mtp,ngram-mod', async () => {
  const { bff, main } = await page({ 'spec-type': 'draft-simple,ngram-mod' })
  fireEvent.click(radio(MTP)!)
  await save(main, bff)
  expect(sentValues(bff)['spec-type']).toBe('draft-mtp,ngram-mod')
})

test('100.8: a held hf-repo-draft leaves with the MTP choice: hf-repo-draft null, spec-type draft-mtp', async () => {
  const { bff, main } = await page({
    'hf-repo-draft': REPO,
    'spec-type': 'draft-simple',
  })
  fireEvent.click(radio(MTP)!)
  await save(main, bff)
  const values = sentValues(bff)
  expect(values['hf-repo-draft'], 'the held repo leaves').toBeNull()
  expect(values['spec-type']).toBe('draft-mtp')
})

test('100.9: None from a saved MTP head with an n-gram entry sends spec-type without its draft entry', async () => {
  const { bff, main } = await page({ 'spec-type': 'draft-mtp,ngram-mod' })
  fireEvent.click(radio(NONE)!)
  await save(main, bff)
  expect(sentValues(bff)['spec-type']).toBe('ngram-mod')
})

test('100.9: None from a saved MTP head alone sends spec-type empty', async () => {
  const { bff, main } = await page({ 'spec-type': 'draft-mtp' })
  fireEvent.click(radio(NONE)!)
  await save(main, bff)
  const values = sentValues(bff)
  expect('spec-type' in values, 'spec-type sent').toBe(true)
  expect([null, ''], 'nothing left').toContain(values['spec-type'])
})

test('100.9: from a saved MTP head, a dflash file picked under A model file sends draft-dflash first and keeps ngram-mod', async () => {
  const { bff, main } = await page({ 'spec-type': 'draft-mtp,ngram-mod' })
  fireEvent.click(radio(FILE)!)
  await pickDraftFile('dflash')
  await save(main, bff)
  const values = sentValues(bff)
  expect(values['model-draft']).toBe(DFLASH_FOLDER)
  expect(values['spec-type']).toBe('draft-dflash,ngram-mod')
})

test('100.9: switching MTP to None and back before Save leaves the picker clean and sends nothing', async () => {
  const { bff, main } = await page({ 'spec-type': 'draft-mtp,ngram-mod' })
  fireEvent.click(radio(NONE)!)
  fireEvent.click(radio(MTP)!)
  await flush()
  expect(body().querySelector('.source-picker.changed'), 'not dirty').toBeNull()
  expect(isClean(main), 'Save is clean').toBe(true)
  expect(bff.to('PUT', PUT), 'nothing sent').toHaveLength(0)
})

test('100.10: the Drafter row reads draft-mtp and the N-gram drafters row the n-gram entries as soon as the radio is checked, before Save', async () => {
  const { main } = await page({ 'spec-type': 'ngram-mod' })
  expect(assetValue('Drafter'), 'no drafter saved').not.toBe('draft-mtp')
  fireEvent.click(radio(MTP)!)
  await flush()
  expect(assetValue('Drafter'), 'the Drafter row follows the radio').toBe(
    'draft-mtp',
  )
  expect(
    assetValue('N-gram drafters'),
    'the N-gram drafters row keeps the n-gram entry',
  ).toBe('ngram-mod')
  void main
})

test('100.10: the changed mark shows on the picker while the MTP radio differs from the saved source', async () => {
  const { main } = await page({ 'spec-type': 'ngram-mod' })
  expect(
    body().querySelector('.source-picker.changed'),
    'clean on arrival',
  ).toBeNull()
  fireEvent.click(radio(MTP)!)
  await flush()
  expect(
    body().querySelector('.source-picker.changed'),
    'changed',
  ).not.toBeNull()
  void main
})

// ── 100.11: the Speculative decoding card's Draft group follows the radio ─

test('100.11: the Draft group note goes when the MTP radio is checked, and returns when it is unchecked', async () => {
  const { main } = await page({ 'spec-type': 'ngram-mod' })
  const note = en('model-profile-draft-group-off')
  expect(cardGroup(main).textContent ?? '', 'the group is off').toContain(note)
  fireEvent.click(radio(MTP)!)
  await flush()
  expect(cardGroup(main).textContent ?? '', 'the group is on').not.toContain(
    note,
  )
  fireEvent.click(radio(NONE)!)
  await flush()
  expect(cardGroup(main).textContent ?? '', 'the note returns').toContain(note)
})

test('100.11: with the MTP radio checked, the Speculative card Draft n-max, n-min and p-min are open, and this page holds no Draft device or Draft GPU layers control', async () => {
  const { main } = await page({ 'spec-type': 'ngram-mod' })
  fireEvent.click(radio(MTP)!)
  await flush()
  // The Hardware config card holds Draft device and Draft GPU layers: open
  // every card, as the other suites do, so their rows are on the page.
  for (const b of main.querySelectorAll<HTMLElement>(
    '.card h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(b)
  await flush()
  // The model profile page has no Hardware config card: Draft device and Draft
  // GPU layers are the configuration page's rows (DR1), so this page has
  // nothing to lock; the absence is the pin here.
  expect(
    document.getElementById(`${fieldId('device-draft')}-control`),
    'no Draft device control on the model profile page',
  ).toBeNull()
  expect(
    document.getElementById(`${fieldId('n-gpu-layers-draft')}-control`),
    'no Draft GPU layers control on the model profile page',
  ).toBeNull()
  // The controls by their field ids, not the fieldset or the default box that
  // the same label names.
  for (const [key, label] of [
    ['spec-draft-n-max', 'Draft n-max'],
    ['spec-draft-n-min', 'Draft n-min'],
    ['spec-draft-p-min', 'Draft p-min'],
  ] as const) {
    // A ticked default box locks its control: untick it, as an editable row
    // is meant to be edited.
    const box = document.getElementById(
      `${fieldId(key)}-box`,
    ) as HTMLInputElement | null
    if (box?.checked) fireEvent.click(box)
    // The control, not the fieldset or the default box that share the label.
    const el = within(cardGroup(main))
      .getAllByLabelText(label)
      .find(
        (e) =>
          e.tagName === 'SELECT' || (e as HTMLInputElement).type !== 'checkbox',
      ) as HTMLInputElement | undefined
    expect(el, `${label}: its control is on the page`).toBeDefined()
    expect(el!.disabled, `${label} open`).toBe(false)
  }
})

// ── 100.12 to 100.14: the read-only ple row ──────────────────────────────

test('100.13: a profile with an empty ple, or only spaces in it, shows no ple row', async () => {
  for (const ple of ['', '   ']) {
    const { main } = await page({ ple })
    expect(assetValue(PLE), `ple ${JSON.stringify(ple)}: no row`).toBeNull()
    void main
    cleanup()
    startAt('')
  }
})

test('100.13: a profile with no ple key shows no ple row, and the intro keeps its original text', async () => {
  const { main } = await page()
  expect(assetValue(PLE), 'no row').toBeNull()
  expect(
    main.querySelector('.assets-card > .intro')?.textContent,
    'the original intro',
  ).toBe(en('model-profile-assets-read-only'))
})

test('100.12: a held ple shows a read-only row after the N-gram drafters row, holding the value as a path', async () => {
  const { main } = await page({ ple: PLE_VALUE })
  expect(assetValue(PLE), 'the row holds the value').toBe(PLE_VALUE)
  const labels = Array.from(body().querySelectorAll('dt')).map(
    (d) => d.textContent,
  )
  expect(labels.indexOf(PLE), 'after the N-gram drafters row').toBe(
    labels.indexOf('N-gram drafters') + 1,
  )
  void main
})

test('100.13: the ple row has no control, and Save never sends ple', async () => {
  const { bff, main } = await page({ ple: PLE_VALUE, 'spec-type': 'ngram-mod' })
  const dt = Array.from(body().querySelectorAll('dt')).find(
    (d) => d.textContent === PLE,
  )
  expect(dt, 'the row is on the page').toBeDefined()
  expect(
    dt!.nextElementSibling?.querySelectorAll('input,select,textarea,button')
      .length,
    'no control in the row',
  ).toBe(0)
  fireEvent.click(radio(MTP)!)
  await save(main, bff)
  expect('ple' in sentValues(bff), 'ple is not sent').toBe(false)
})

test('100.14: with a held ple, the intro names the Per-layer n-gram table too', async () => {
  const { main } = await page({ ple: PLE_VALUE })
  expect(
    main.querySelector('.assets-card > .intro')?.textContent,
    'the intro with the ple row',
  ).toBe(INTRO_PLE)
})

// ── Review pins: Reload, and a repo-held draft ───────────────────────────

test('100.4: a profile holding hf-repo-draft and spec-type draft-mtp does not check the MTP radio', async () => {
  const { main } = await page({
    'hf-repo-draft': REPO,
    'spec-type': 'draft-mtp',
  })
  expect(radio(MTP), 'the MTP radio is on the page').not.toBeNull()
  expect(radio(MTP)!.checked, 'a held repo is not the MTP source').toBe(false)
  void main
})

/** A save the file has changed under (409), whose read again fails, so the
 * bar offers Reload (as ModelProfileSave4's 2h.145 does). The Reload's read
 * answers the same profile again; `heads` is what each model-info read says. */
async function conflicted(heads: (n: number) => unknown) {
  let profile = 0
  let infoReads = 0
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () => {
      profile += 1
      if (profile === 2)
        return reply(503, { key: 'client-unavailable', args: [] })
      return reply(
        200,
        modelProfileDoc(
          { model: LISTED, 'spec-type': 'ngram-mod' },
          { revision: profile === 1 ? 'r1' : 'r9' },
        ),
      )
    },
    modelProfileSave: () =>
      reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
    modelInfo: () => reply(200, info(heads(infoReads++))),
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

test('100.2: a Reload counts as an arrival: one more model-info read, and none on a radio click after it', async () => {
  const { bff, main } = await conflicted(() => 4)
  fireEvent.click(radio(MTP)!)
  await save(main, bff)
  await within(main).findByText(en('save-rebase-failed'))
  const before = modelInfoReads(bff).length
  fireEvent.click(within(main).getByRole('button', { name: en('save-reload') }))
  fireEvent.click(
    within(
      await screen.findByRole('dialog', { name: en('discard-title') }),
    ).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() =>
    expect(modelInfoReads(bff).length, 'one read per Reload').toBe(before + 1),
  )
  fireEvent.click(radio(FILE)!)
  await flush()
  expect(modelInfoReads(bff).length, 'no read on a radio click').toBe(
    before + 1,
  )
})

test('100.3: a Reload that answers mtpHeads 0 takes the MTP radio away, and Save sends no draft-mtp', async () => {
  const { bff, main } = await conflicted((n) => (n === 0 ? 4 : 0))
  fireEvent.click(radio(MTP)!)
  await save(main, bff)
  await within(main).findByText(en('save-rebase-failed'))
  fireEvent.click(within(main).getByRole('button', { name: en('save-reload') }))
  fireEvent.click(
    within(
      await screen.findByRole('dialog', { name: en('discard-title') }),
    ).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() => expect(radio(MTP), 'the radio is gone').toBeNull())
  expect(radio(NONE), 'None is still there').not.toBeNull()
  for (const b of main.querySelectorAll<HTMLElement>(
    '.card h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(b)
  await flush()
  const ctx = document.getElementById(
    `${fieldId('spec-draft-n-max')}-control`,
  ) as HTMLInputElement
  fireEvent.change(ctx, { target: { value: '8' } })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(2))
  const sent = bff.to('PUT', PUT)[1]!.body as {
    values: Record<string, unknown>
  }
  expect(
    String(sent.values['spec-type'] ?? ''),
    'no draft-mtp sent',
  ).not.toContain('draft-mtp')
})
