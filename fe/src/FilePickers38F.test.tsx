// Brief 38 (fe/briefs/38-file-pickers.md), slice 38F: the projector and the
// draft model as editable pickers on the model profile page's Assets card (the
// create form has none: the brief's 38F section names the Assets card alone).
// 38 F.11 is the designer's review; its states are the `model-profile-projector`
// states of fe/ux/check.js. The new texts are the brief's section 4 English,
// written as literals here (the strings file is the coder's): a pin that read
// them through the file would be a tautology.
//
// Assumptions the brief leaves open (named in the report): the three pickers are
// told apart by their order (F.1: model, projector, draft), the projector's
// combobox is named `MMProj file` and the draft file's `Draft model file`
// (F.10, renamed by brief 39 DL1.1), the draft's repo field is named
// `Draft model Hugging Face repo` (amended brief),
// and a picker's refusal and focus are judged by document position between the
// picker's first radio and the next picker's.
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
import {
  HF_FILES,
  HF_REPO,
  MODELS_DIR,
  MODEL_FILES,
  accName,
  deferred,
  en,
  fakeBff,
  hfFilesBody,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type ModelFileRow,
} from './test/bff.ts'

const T = {
  none: 'None',
  file: 'A model file',
  // 38 F.1 (amended in the 38F review): the projector's own radio text.
  mmFile: 'A projector file',
  hf: 'A Hugging Face repo',
  browseModel: 'Browse files for Model file',
  browseMm: 'Browse files for MMProj file',
  browseDraft: 'Browse files for Draft model file',
  titleMm: 'Choose the projector file',
  titleDraft: 'Choose the draft model file',
  titleSearch: 'Search Hugging Face',
  filter: 'Filter',
  showAll: 'Show every .gguf file',
  choose: 'Choose',
  cancel: 'Cancel',
  noneOfKind:
    'No file in the models folder looks like one for this field. Show every .gguf file to pick another.',
  fromRepo: (name: string) =>
    `With a Hugging Face model, llama.cpp downloads the repo's projector by itself (${name}), so this can stay None.`,
  fromRepoUnnamed:
    "With a Hugging Face model, llama.cpp downloads the repo's projector by itself when it has one, so this can stay None.",
  ambiguous:
    'Several files share this tag, and a draft model can name only a tag: pick another quant.',
}

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const OUTSIDE = '/elsewhere/odd-model.gguf'
const MM_TOP = `${MODELS_DIR}/Qwen3-27B-Q8_0-mmproj-BF16.gguf`
const MM_SUB = `${MODELS_DIR}/vision/mmproj-gemma-F16.gguf`
// AMENDED by 46.4 (19e-A): the draft offers drafters only, so the draft file
// is a drafter of the folder. Was: gemma/gemma-3-12b-it-Q4_K_M.gguf (a plain model).
const DRAFT_FILE = `${MODELS_DIR}/qwen/Qwen3-27B-mtp-draft.gguf`
const DRAFT_REPO = `${HF_REPO}:Q4_K_M`
const SEARCH_REPO = 'unsloth/Qwen3-8B-GGUF'

const FILES: ModelFileRow[] = [
  ...MODEL_FILES,
  {
    path: MM_SUB,
    size: 800_000_000,
    shards: 1,
    category: 'vision',
  },
]

const SEARCH = {
  query: 'qwen3',
  sort: 'downloads',
  spec: null,
  more: false,
  repos: [
    {
      repo: SEARCH_REPO,
      downloads: 1000,
      likes: 10,
      updated: '2026-11-20T10:00:00.000Z',
      gated: false,
      params: 8_200_000_000,
      kind: 'dense',
      quants: ['Q4_K_M'],
      mmproj: false,
    },
  ],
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
type Opened = { bff: Bff; main: HTMLElement }

/** The page of a profile with `values`, the Assets card open on arrival. */
async function page(
  values: Record<string, string> = {},
  options: BffOptions = {},
): Promise<Opened> {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({
    modelFiles: FILES,
    hfSearch: SEARCH,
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
  if (values.model !== '')
    await waitFor(() => expect(folderReads(bff)).toHaveLength(1))
  await flush()
  return { bff, main }
}

const body = () => document.getElementById('model-profile-assets-body')!
const folderReads = (bff: Bff) => bff.to('GET', '/api/node/model-files')
const hfReads = (bff: Bff) =>
  bff.calls.filter((c) => c.path.startsWith('/api/hf/files?'))
const puts = (bff: Bff) => bff.calls.filter((c) => c.method === 'PUT')

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

async function flush(n = 3) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const isClean = (main: HTMLElement) =>
  saveButton(main).getAttribute('aria-disabled') === 'true'

const radiosNamed = (name: string) =>
  within(body()).getAllByRole('radio', { name }) as HTMLInputElement[]
/** The projector's choices (F.1 order: model source, projector, draft). */
const mm = () => ({
  none: radiosNamed(T.none)[0]!,
  file: radiosNamed(T.mmFile)[0]!,
})
const draft = () => ({
  none: radiosNamed(T.none)[1]!,
  file: radiosNamed(T.file)[1]!,
  hf: radiosNamed(T.hf)[1]!,
})
const mmBox = () =>
  within(body()).getByRole('combobox', {
    name: 'MMProj file',
  }) as HTMLInputElement
const draftBox = () =>
  within(body()).getByRole('combobox', {
    name: 'Draft model file',
  }) as HTMLInputElement
/** The draft's repo field, named by `model-profile-draft-hf-repo`. */
const draftRepo = () =>
  within(body()).getByRole('textbox', {
    name: 'Draft model Hugging Face repo',
  }) as HTMLInputElement

async function pickIn(box: HTMLInputElement, text: string) {
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  const option = await within(body()).findByRole('option', {
    name: new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')),
  })
  fireEvent.click(option)
}

function sentValues(bff: Bff): Record<string, unknown> {
  expect(puts(bff), 'one save').toHaveLength(1)
  return (puts(bff)[0]!.body as { values: Record<string, unknown> }).values
}
/** An empty value or a null removes the key (38 K.4). */
const emptied = (values: Record<string, unknown>, key: string) => {
  expect(key in values, `${key} is sent`).toBe(true)
  expect([null, ''], `${key} is empty`).toContain(values[key])
}

const dlg = (title: string) => screen.getByRole('dialog', { name: title })
const dlgRadios = (d: HTMLElement) =>
  within(d).getAllByRole('radio') as HTMLInputElement[]
const dlgNames = (d: HTMLElement) =>
  dlgRadios(d).map((r) => r.labels?.[0]?.textContent?.trim() ?? '')

async function openBrowse(button: string, title: string) {
  press(within(body()).getByRole('button', { name: button }))
  await screen.findByRole('dialog', { name: title })
  return dlg(title)
}

/** The draft's Hugging Face choice, the repo typed, Show quants read. */
async function draftQuants(repo = HF_REPO) {
  press(draft().hf)
  fireEvent.change(draftRepo(), { target: { value: repo } })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await within(body()).findByRole('group', { name: en('hf-quant-legend') })
}

function quantRadio(root: HTMLElement, tag: string): HTMLInputElement {
  return (within(root).getAllByRole('radio') as HTMLInputElement[]).find((r) =>
    r.labels?.[0]?.textContent?.startsWith(tag),
  )!
}

const searchOpener = () =>
  within(body()).getByRole('button', {
    name: 'Search Hugging Face for Draft model Hugging Face repo',
  })

const follows = (a: Node, b: Node) =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING)

// ── 38 F.1 ──────────────────────────────────────────────────────────────────

test('38 F.1: the Assets card shows the choices in the GUI order: the model source, then the projector (None, A projector file), then the draft model (None, A model file, A Hugging Face repo); the main model has no None', async () => {
  await page()
  const names = (
    within(body()).getAllByRole('radio') as HTMLInputElement[]
  ).map((r) => r.labels?.[0]?.textContent?.trim())
  expect(names).toEqual([T.file, T.hf, T.none, T.mmFile, T.none, T.file, T.hf])
})

test('38 F.1: each optional picker is a radio group named by its legend, the projector MMProj and the draft Draft model', async () => {
  await page()
  const legend = (r: HTMLInputElement) =>
    r.closest('fieldset')?.querySelector('legend')?.textContent?.trim()
  expect(legend(mm().none)).toBe('MMProj')
  expect(legend(mm().file)).toBe('MMProj')
  expect(legend(draft().none)).toBe('Draft model')
  expect(legend(draft().hf)).toBe('Draft model')
})

test('38 F.1: the MMProj and Draft model rows of the read-only list are gone, the Project URL, Drafter and N-gram drafters stay', async () => {
  await page({ mmproj: MM_TOP, 'model-draft': DRAFT_FILE })
  const terms = [...body().querySelectorAll('dt')].map((d) =>
    d.textContent?.trim(),
  )
  expect(terms).not.toContain('MMProj')
  expect(terms).not.toContain(en('model-profile-draft-model'))
  expect(terms).toEqual(
    expect.arrayContaining([
      en('model-profile-project-url'),
      en('model-profile-drafter'),
      en('model-profile-ngram-drafters'),
    ]),
  )
})

test('38 F.1: a profile naming neither key has None checked on both pickers and the page is clean', async () => {
  const { main } = await page()
  expect(mm().none.checked).toBe(true)
  expect(draft().none.checked).toBe(true)
  expect(isClean(main)).toBe(true)
})

test('38 F.1: a listed projector and a listed draft file check A model file with the combobox on the path', async () => {
  await page({ mmproj: MM_TOP, 'model-draft': DRAFT_FILE })
  expect(mm().file.checked).toBe(true)
  expect(mmBox().value).toBe(MM_TOP)
  expect(draft().file.checked).toBe(true)
  expect(draftBox().value).toBe(DRAFT_FILE)
})

test('38 F.1: a saved hf-repo-draft checks A Hugging Face repo with the repo text', async () => {
  await page({ 'hf-repo-draft': DRAFT_REPO })
  expect(draft().hf.checked).toBe(true)
  expect(draftRepo().value).toBe(DRAFT_REPO)
})

// ── 38 F.2 ──────────────────────────────────────────────────────────────────

test('38 F.2: the projector combobox offers only names holding mmproj', async () => {
  await page()
  press(mm().file)
  await pickIn(mmBox(), 'mmproj-gemma')
  expect(mmBox().value).toBe(MM_SUB)
  mmBox().focus()
  fireEvent.keyDown(mmBox(), { key: 'ArrowDown' })
  const options = within(body()).getAllByRole('option')
  expect(options.length).toBeGreaterThan(0)
  for (const o of options) expect(o.textContent).toMatch(/mmproj/)
})

test('38 F.2: Browse for MMProj opens "Choose the projector file" listing the names holding mmproj, Show every .gguf file lifts the rule, and opening sends no request', async () => {
  const { bff } = await page()
  press(mm().file)
  const before = bff.calls.length
  const d = await openBrowse(T.browseMm, T.titleMm)
  expect(dialogs.opened).toContain(d)
  expect(d.parentElement).toBe(document.body)
  expect(bff.calls.length, 'no request on open').toBe(before)
  const names = dlgNames(d)
  expect(names).toHaveLength(2)
  for (const n of names) expect(n).toMatch(/mmproj/)
  press(within(d).getByRole('checkbox', { name: T.showAll }))
  await waitFor(() => expect(dlgRadios(d).length).toBeGreaterThan(2))
  expect(dlgNames(d).join('|')).toContain('Qwen3-27B-Q8_0.gguf')
})

test('38 F.2: a folder of models and no projector says browse-none-of-kind in the dialog', async () => {
  await page(
    {},
    { modelFiles: MODEL_FILES.filter((f) => !/mmproj/.test(f.path)) },
  )
  press(mm().file)
  const d = await openBrowse(T.browseMm, T.titleMm)
  expect(within(d).queryAllByRole('radio')).toHaveLength(0)
  expect(d.textContent).toContain(T.noneOfKind)
})

test('38 F.2: the saved projector is checked on open; Choose sets the combobox, closes, focuses Browse, says file-picked and marks the page changed', async () => {
  const { main } = await page({ mmproj: MM_TOP })
  const d = await openBrowse(T.browseMm, T.titleMm)
  expect(dlgRadios(d).filter((r) => r.checked)).toHaveLength(1)
  press(within(d).getByRole('radio', { name: /^mmproj-gemma-F16/ }))
  expect(mmBox().value, 'nothing changes before Choose').toBe(MM_TOP)
  press(within(d).getByRole('button', { name: T.choose }))
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: T.titleMm })).toBeNull(),
  )
  expect(mmBox().value).toBe(MM_SUB)
  expect(document.activeElement).toBe(
    within(body()).getByRole('button', { name: T.browseMm }),
  )
  expect(body().textContent).toContain('mmproj-gemma-F16.gguf picked.')
  expect(isClean(main)).toBe(false)
})

test('38 F.2: Cancel leaves the projector unchanged and the focus on its Browse', async () => {
  const { main } = await page({ mmproj: MM_TOP })
  const d = await openBrowse(T.browseMm, T.titleMm)
  press(within(d).getByRole('radio', { name: /^mmproj-gemma-F16/ }))
  press(within(d).getByRole('button', { name: T.cancel }))
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: T.titleMm })).toBeNull(),
  )
  expect(mmBox().value).toBe(MM_TOP)
  expect(isClean(main)).toBe(true)
  expect(document.activeElement).toBe(
    within(body()).getByRole('button', { name: T.browseMm }),
  )
})

// ── 38 F.3 ──────────────────────────────────────────────────────────────────

test('38 F.3: the projector has no Hugging Face choice and no Search button: two Hugging Face radios (model, draft) and two Search buttons in all', async () => {
  await page()
  press(mm().file)
  expect(radiosNamed(T.hf)).toHaveLength(2)
  const searches = within(body()).queryAllByRole('button', {
    name: /^Search Hugging Face for (Draft model )?Hugging Face repo$/,
    hidden: true,
  })
  expect(searches.map(accName)).toHaveLength(2)
})

// Amended by 40 F.8 (brief 40, 19c-Fa): the mmproj-from-repo note is gone, so
// the sentences T.fromRepo and T.fromRepoUnnamed must not show, before or after
// a quant is checked. The From the model's repo choice is pinned in SameRepo40a.
test('38 F.3 (40 F.8): with the model source a repo no mmproj-from-repo note shows, before or after a quant is checked', async () => {
  await page({ model: '', 'hf-repo': `${HF_REPO}:Q4_K_M` })
  expect(body().textContent).not.toContain(T.fromRepoUnnamed)
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await within(body()).findByRole('group', { name: en('hf-quant-legend') })
  expect(body().textContent).not.toContain(T.fromRepo('mmproj-F16.gguf'))
  press(quantRadio(body(), 'Q8_0'))
  expect(body().textContent).not.toContain(T.fromRepoUnnamed)
})

test('38 F.3: with the model source a file the projector line is not shown', async () => {
  await page()
  expect(body().textContent).not.toContain('downloads the repo')
})

// ── 38 F.4 ──────────────────────────────────────────────────────────────────

// AMENDED by 46.5 (19e-A): Browse on the draft lists the drafters (the names
// holding mtp-, dflash-, dspark- or eagle3-) and no plain model, so the
// projector and imatrix names stay out. Was: the model kind rule, which listed
// the plain models and hid every drafter.
test('38 F.4: the draft file choice has Browse "Choose the draft model file" listing the drafters only, with no Show every .gguf file (46.5)', async () => {
  const { bff } = await page()
  press(draft().file)
  const before = bff.calls.length
  const d = await openBrowse(T.browseDraft, T.titleDraft)
  expect(bff.calls.length, 'no request on open').toBe(before)
  const names = dlgNames(d).join('|')
  expect(names).toContain('Qwen3-27B-mtp-draft.gguf')
  for (const hidden of ['mmproj', 'imatrix', 'gemma-3-12b', 'qwen2.5'])
    expect(names).not.toContain(hidden)
  expect(
    within(d).queryByRole('checkbox', { name: T.showAll }),
    'no Show every .gguf file on the draft',
  ).toBeNull()
  press(within(d).getByRole('radio', { name: /^Qwen3-27B-mtp-draft/ }))
  press(within(d).getByRole('button', { name: T.choose }))
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: T.titleDraft })).toBeNull(),
  )
  expect(draftBox().value).toBe(DRAFT_FILE)
  expect(document.activeElement).toBe(
    within(body()).getByRole('button', { name: T.browseDraft }),
  )
})

test('38 F.4: the draft Hugging Face choice has Show quants (one listing read) and Search Hugging Face', async () => {
  const { bff } = await page()
  press(draft().hf)
  expect(searchOpener()).toBeTruthy()
  await draftQuants()
  expect(hfReads(bff)).toHaveLength(1)
  expect(
    (within(body()).getAllByRole('radio') as HTMLInputElement[]).filter((r) =>
      r.labels?.[0]?.textContent?.startsWith('Q8_0'),
    ),
  ).toHaveLength(1)
})

test('38 F.4: Search for the draft fills the repo text with the quant value, checks it, closes, focuses its opener and says quant-picked', async () => {
  const { bff, main } = await page()
  press(draft().hf)
  const opener = searchOpener()
  press(opener)
  const d = await screen.findByRole('dialog', { name: T.titleSearch })
  fireEvent.change(within(d).getByRole('searchbox', { name: 'Search' }), {
    target: { value: 'qwen3' },
  })
  press(within(d).getByRole('button', { name: 'Search' }))
  press(await within(d).findByRole('button', { name: SEARCH_REPO }))
  await within(d).findByRole('heading', { level: 3, name: SEARCH_REPO })
  await within(d).findAllByRole('radio')
  press(quantRadio(d, 'Q4_K_M'))
  press(within(d).getByRole('button', { name: T.choose }))
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: T.titleSearch })).toBeNull(),
  )
  expect(draft().hf.checked).toBe(true)
  expect(draftRepo().value).toBe(DRAFT_REPO)
  expect(quantRadio(body(), 'Q4_K_M').checked).toBe(true)
  expect(document.activeElement).toBe(opener)
  expect(body().textContent).toContain(`${DRAFT_REPO} picked.`)
  expect(hfReads(bff), 'the listing of step 2 only').toHaveLength(1)
  expect(isClean(main)).toBe(false)
})

// ── 38 F.5 ──────────────────────────────────────────────────────────────────

test('38 F.5: in the field a draft quant whose value has hf-file is disabled with hf-quant-draft-ambiguous beside it, the others enabled', async () => {
  await page()
  await draftQuants()
  expect(quantRadio(body(), 'BF16').disabled).toBe(true)
  expect(quantRadio(body(), 'Q8_0').disabled).toBe(false)
  expect(within(body()).getByText(T.ambiguous)).toBeTruthy()
})

test('38 F.5: in the Search dialog step 2 the same quant is disabled with the same text, and a default that is ambiguous checks nothing', async () => {
  const ambiguousDefault: typeof HF_FILES = HF_FILES.map((r) => ({
    ...r,
    default: r.tag === 'BF16',
  }))
  await page({}, { hfFiles: ambiguousDefault })
  press(draft().hf)
  press(searchOpener())
  const d = await screen.findByRole('dialog', { name: T.titleSearch })
  fireEvent.change(within(d).getByRole('searchbox', { name: 'Search' }), {
    target: { value: 'qwen3' },
  })
  press(within(d).getByRole('button', { name: 'Search' }))
  press(await within(d).findByRole('button', { name: SEARCH_REPO }))
  await within(d).findAllByRole('radio')
  expect(quantRadio(d, 'BF16').disabled).toBe(true)
  expect(quantRadio(d, 'Q8_0').disabled).toBe(false)
  expect(within(d).getByText(T.ambiguous)).toBeTruthy()
  expect(
    (within(d).getAllByRole('radio') as HTMLInputElement[]).filter(
      (r) => r.checked,
    ),
  ).toHaveLength(0)
  expect(
    within(d)
      .getByRole('button', { name: T.choose })
      .getAttribute('aria-disabled'),
  ).toBe('true')
})

test('38 F.5: the main model keeps the ambiguous quant enabled (only the draft refuses it)', async () => {
  await page({ model: '', 'hf-repo': `${HF_REPO}:Q4_K_M` })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await within(body()).findByRole('group', { name: en('hf-quant-legend') })
  expect(quantRadio(body(), 'BF16').disabled).toBe(false)
  expect(body().textContent).not.toContain(T.ambiguous)
})

test('38 F.5 (38F review): in the field the disabled ambiguous quant is muted and its reason sits on its own muted line inside its label', async () => {
  await page()
  await draftQuants()
  const label = quantRadio(body(), 'BF16').labels![0]!
  const reason = within(label).getByText(T.ambiguous)
  expect(reason, 'the reason is its own element, not the label').not.toBe(label)
  expect(reason.classList.contains('muted'), 'the reason is muted').toBe(true)
  expect(
    label.classList.contains('muted') ||
      [...label.querySelectorAll('.muted')].some(
        (el) => el !== reason && /^BF16/.test(el.textContent ?? ''),
      ),
    'the quant text is muted while disabled',
  ).toBe(true)
  const ok = quantRadio(body(), 'Q8_0').labels![0]!
  expect(ok.classList.contains('muted'), 'an enabled quant is not muted').toBe(
    false,
  )
})

test('38 F.5: in the field the disabled quant label holds the radio and ONE wrapper span holding the quant text and the reason, as step 2 does (38F review D1)', async () => {
  await page()
  await draftQuants()
  const radio = quantRadio(body(), 'BF16')
  const label = radio.labels![0]!
  const kids = [...label.children]
  expect(
    kids.map((el) => el.tagName),
    'the label element children: the radio and one span',
  ).toEqual(['INPUT', 'SPAN'])
  expect(kids[0]).toBe(radio)
  const wrap = kids[1]!
  const reason = within(label).getByText(T.ambiguous)
  expect(reason).not.toBe(wrap)
  expect(wrap.contains(reason), 'the reason is inside the wrapper').toBe(true)
  const text = [...wrap.querySelectorAll('span')].find(
    (el) => el !== reason && /^BF16/.test(el.textContent ?? ''),
  )
  expect(text, 'the quant text span is inside the wrapper').toBeTruthy()
})

test('38 F.5 (38F review): step 2 of the Search dialog draws the disabled quant the same way', async () => {
  await page()
  press(draft().hf)
  press(searchOpener())
  const d = await screen.findByRole('dialog', { name: T.titleSearch })
  fireEvent.change(within(d).getByRole('searchbox', { name: 'Search' }), {
    target: { value: 'qwen3' },
  })
  press(within(d).getByRole('button', { name: 'Search' }))
  press(await within(d).findByRole('button', { name: SEARCH_REPO }))
  await within(d).findAllByRole('radio')
  const label = quantRadio(d, 'BF16').labels![0]!
  const reason = within(label).getByText(T.ambiguous)
  expect(reason).not.toBe(label)
  expect(reason.classList.contains('muted')).toBe(true)
  expect(
    label.classList.contains('muted') ||
      [...label.querySelectorAll('.muted')].some(
        (el) => el !== reason && /^BF16/.test(el.textContent ?? ''),
      ),
  ).toBe(true)
})

test('38 F.11 (38F review): every status line of the Assets card stays rendered when empty (no hidden, a live region)', async () => {
  await page()
  const lines = [...body().querySelectorAll('p[role="status"]')]
  expect(lines.length).toBeGreaterThanOrEqual(3)
  for (const p of lines) {
    expect(p.hasAttribute('hidden'), 'not hidden').toBe(false)
    expect(p.getAttribute('aria-live')).toBe('polite')
  }
})

// ── 38 F.6 ──────────────────────────────────────────────────────────────────

test('38 F.6: a picked projector is saved as mmproj alone: no draft key rides along', async () => {
  const { bff, main } = await page()
  press(mm().file)
  await pickIn(mmBox(), 'mmproj-gemma')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values.mmproj).toBe(MM_SUB)
  for (const k of ['model-draft', 'hf-repo-draft', 'model'])
    expect(k in values, `${k} is not sent`).toBe(false)
})

test('38 F.6: a picked draft file is saved as model-draft, and a held hf-repo-draft is sent empty (the source switch)', async () => {
  const { bff, main } = await page({ 'hf-repo-draft': DRAFT_REPO })
  press(draft().file)
  await pickIn(draftBox(), 'mtp-draft')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-draft']).toBe(DRAFT_FILE)
  emptied(values, 'hf-repo-draft')
  expect('mmproj' in values).toBe(false)
})

test('38 F.6: a picked draft quant is saved as hf-repo-draft with the quant value, and a held model-draft is sent empty', async () => {
  const { bff, main } = await page({ 'model-draft': DRAFT_FILE })
  await draftQuants()
  press(quantRadio(body(), 'Q8_0'))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['hf-repo-draft']).toBe(`${HF_REPO}:Q8_0`)
  emptied(values, 'model-draft')
  expect('hf-file' in values, 'no hf-file for a draft').toBe(false)
})

test('38 F.6: None on both pickers sends the keys the profile held empty and nothing else of the picker', async () => {
  const { bff, main } = await page({
    mmproj: MM_TOP,
    'model-draft': DRAFT_FILE,
  })
  press(mm().none)
  press(draft().none)
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  emptied(values, 'mmproj')
  emptied(values, 'model-draft')
  expect('hf-repo-draft' in values, 'the key the profile never held').toBe(
    false,
  )
})

test('38 F.6: None on a held hf-repo-draft sends it empty', async () => {
  const { bff, main } = await page({ 'hf-repo-draft': DRAFT_REPO })
  press(draft().none)
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  emptied(sentValues(bff), 'hf-repo-draft')
})

test('38 F.6: the draft with no file picked says field-error-pick-file at Save and with no quant checked field-error-pick-quant, and sends nothing', async () => {
  const { bff, main } = await page()
  press(draft().file)
  fireEvent.click(saveButton(main))
  await within(body()).findByText(en('field-error-pick-file'))
  press(draft().hf)
  fireEvent.click(saveButton(main))
  await within(body()).findByText(en('field-error-pick-quant'))
  expect(puts(bff)).toHaveLength(0)
})

// ── 38 F.7 ──────────────────────────────────────────────────────────────────

test('38 F.7: a projector outside the folder is kept: its path in the box, model-file-kept under it, the page clean, and another edit saves with no picker key', async () => {
  const { bff, main } = await page({ mmproj: OUTSIDE, 'top-k': '20' })
  expect(mm().file.checked).toBe(true)
  expect(mmBox().value).toBe(OUTSIDE)
  expect(body().textContent).toContain(en('model-file-kept'))
  expect(isClean(main)).toBe(true)
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-K' }), {
    target: { value: '7' },
  })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['top-k']).toBe('7')
  for (const k of ['mmproj', 'model-draft', 'hf-repo-draft'])
    expect(k in values, `${k} is not sent`).toBe(false)
})

test('38 F.7: a draft file outside the folder and a draft repo are kept the same way, saved unchanged', async () => {
  const { bff, main } = await page({
    'model-draft': OUTSIDE,
    'top-k': '20',
  })
  expect(draftBox().value).toBe(OUTSIDE)
  // AMENDED by 46.9 (19e-A): the draft's kept file reads draft-plain-kept with
  // its base name, in place of model-file-kept. Was: en('model-file-kept').
  expect(body().textContent).toContain(en('draft-plain-kept', 'odd-model.gguf'))
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-K' }), {
    target: { value: '7' },
  })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect('model-draft' in sentValues(bff)).toBe(false)
  cleanup()
  startAt('')
  const again = await page({ 'hf-repo-draft': DRAFT_REPO, 'top-k': '20' })
  expect(draft().hf.checked).toBe(true)
  expect(body().textContent).toContain(en('hf-repo-kept'))
  expect(hfReads(again.bff), 'no listing until Show quants').toHaveLength(0)
  fireEvent.change(within(again.main).getByRole('textbox', { name: 'Top-K' }), {
    target: { value: '7' },
  })
  fireEvent.click(saveButton(again.main))
  await waitFor(() => expect(puts(again.bff)).toHaveLength(1))
  expect('hf-repo-draft' in sentValues(again.bff)).toBe(false)
})

// ── 38 F.8 ──────────────────────────────────────────────────────────────────

const shown = (main: HTMLElement, text: string) => {
  const el = within(main).queryByText(text)
  return el !== null && el.closest('[hidden]') === null
}

test('38 F.8: the Vision card note model-profile-vision-off shows with no projector and goes the moment one is picked (the edited value, before Save)', async () => {
  const { main } = await page()
  expect(shown(main, en('model-profile-vision-off'))).toBe(true)
  press(mm().file)
  await pickIn(mmBox(), 'mmproj-gemma')
  expect(shown(main, en('model-profile-vision-off'))).toBe(false)
})

test('38 F.8: with a saved projector the Vision card has no note, and None brings it back before Save', async () => {
  const { main } = await page({ mmproj: MM_TOP })
  expect(shown(main, en('model-profile-vision-off'))).toBe(false)
  press(mm().none)
  expect(shown(main, en('model-profile-vision-off'))).toBe(true)
})

// ── 38 F.9 ──────────────────────────────────────────────────────────────────

type Refusal = [
  string,
  string,
  string[],
  string,
  () => Promise<void> | void,
  () => HTMLElement,
  'mm' | 'draft',
]
const REFUSALS: Refusal[] = [
  [
    'model-profile-model-not-listed',
    'mmproj',
    [MM_SUB],
    `${MM_SUB} is no longer in the models folder. Read the folder again and pick a file.`,
    async () => {
      press(mm().file)
      await pickIn(mmBox(), 'mmproj-gemma')
    },
    () => mmBox(),
    'mm',
  ],
  [
    'model-profile-model-not-listed',
    'model-draft',
    [DRAFT_FILE],
    `${DRAFT_FILE} is no longer in the models folder. Read the folder again and pick a file.`,
    async () => {
      press(draft().file)
      await pickIn(draftBox(), 'mtp-draft')
    },
    () => draftBox(),
    'draft',
  ],
  [
    'model-profile-bad-source',
    'model-draft',
    [ID],
    'Model profile Qwen3-27B names its draft model twice, as a file and as a Hugging Face repo. Pick one of the two, or None.',
    async () => {
      press(draft().file)
      await pickIn(draftBox(), 'mtp-draft')
    },
    () => draftBox(),
    'draft',
  ],
  [
    'hf-repo-invalid',
    'hf-repo-draft',
    [HF_REPO],
    en('api-hf-repo-invalid', HF_REPO),
    async () => {
      await draftQuants()
      press(quantRadio(body(), 'Q8_0'))
    },
    () => draftRepo(),
    'draft',
  ],
  [
    'model-profile-file-not-listed',
    'hf-repo-draft',
    [HF_REPO, 'Q8_0'],
    en('api-model-profile-file-not-listed', HF_REPO, 'Q8_0'),
    async () => {
      await draftQuants()
      press(quantRadio(body(), 'Q8_0'))
    },
    () => draftRepo(),
    'draft',
  ],
]

for (const [key, field, args, text, setup, control, which] of REFUSALS) {
  test(`38 F.9: a 422 ${key} (field ${field}) opens the Assets card, shows its text under the ${which === 'mm' ? 'projector' : 'draft'} picker and puts the focus inside that picker`, async () => {
    const { main } = await page(
      {},
      { modelProfileSave: () => reply(422, { key, args, field }) },
    )
    await setup()
    press(document.getElementById('model-profile-assets-toggle')!)
    expect(body().hasAttribute('hidden'), 'the card is closed').toBe(true)
    fireEvent.click(saveButton(main))
    const line = await within(body()).findByText(text)
    expect(body().hasAttribute('hidden'), 'the card opened').toBe(false)
    const mmFirst = mm().none
    const draftFirst = draft().none
    if (which === 'mm') {
      expect(follows(mmFirst, line), 'after the projector').toBe(true)
      expect(follows(line, draftFirst), 'before the draft').toBe(true)
    } else {
      expect(follows(draftFirst, line), 'after the draft choices').toBe(true)
    }
    const at = document.activeElement as HTMLElement
    expect(at).not.toBe(saveButton(main))
    expect(body().contains(at), 'the focus is in the card').toBe(true)
    if (which === 'mm') {
      expect(
        at === mmFirst || follows(mmFirst, at),
        'from the projector on',
      ).toBe(true)
      expect(follows(at, draftFirst), 'before the draft').toBe(true)
    } else {
      expect(
        at === draftFirst || follows(draftFirst, at),
        'from the draft on',
      ).toBe(true)
    }
    expect(control().getAttribute('aria-invalid')).toBe('true')
  })
}

test('38 F.9: a bad-source refusal with field model keeps the main model text, not the draft one', async () => {
  const { main } = await page(
    {},
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'model-profile-bad-source',
          args: [ID],
          field: 'model',
        }),
    },
  )
  press(mm().file)
  await pickIn(mmBox(), 'mmproj-gemma')
  fireEvent.click(saveButton(main))
  await within(body()).findByText(
    `Model profile ${ID} must name exactly one model: a file or a Hugging Face repo. Pick one of the two.`,
  )
})

for (const [what, field, pick, box, line] of [
  [
    'projector',
    'mmproj',
    async () => {
      press(mm().file)
      await pickIn(mmBox(), 'mmproj-gemma')
    },
    () => mmBox(),
    'mmproj-gemma-F16.gguf picked.',
  ],
  [
    'draft',
    'model-draft',
    async () => {
      press(draft().file)
      await pickIn(draftBox(), 'mtp-draft')
    },
    () => draftBox(),
    'Qwen3-27B-mtp-draft.gguf picked.',
  ],
] as const) {
  test(`38 F.9 (38F review): a refusal of the ${what} field clears that picker's picked line`, async () => {
    const { main } = await page(
      {},
      {
        modelProfileSave: () =>
          reply(422, {
            key: 'model-profile-model-not-listed',
            args: ['/x.gguf'],
            field,
          }),
      },
    )
    await pick()
    expect(body().textContent).toContain(line)
    fireEvent.click(saveButton(main))
    await within(body()).findByText(/no longer in the models folder/)
    expect(box().getAttribute('aria-invalid')).toBe('true')
    expect(body().textContent, 'the picked line is gone').not.toContain(line)
  })
}

// ── 38 F.10 ─────────────────────────────────────────────────────────────────

test('38 F.10: the three Browse buttons of the page have three names, in order: for Model file, for MMProj file, for Draft model file (39 DL1.1)', async () => {
  await page()
  press(mm().file)
  press(draft().file)
  const names = within(body())
    .getAllByRole('button', { name: /^Browse/, hidden: true })
    .map(accName)
  expect(names).toEqual([T.browseModel, T.browseMm, T.browseDraft])
})

// ── The folder is read once for the three fields ────────────────────────────

test('38 F: opening the card reads the models folder once for the model, the projector and the draft', async () => {
  const { bff } = await page({ mmproj: MM_TOP, 'model-draft': DRAFT_FILE })
  expect(folderReads(bff)).toHaveLength(1)
})

// ── An older listing never lands on the draft after a source switch ─────────

test('38 F.4: switching the draft back to None while Show quants is read leaves the page clean and no quant shown when the answer lands', async () => {
  const slow = deferred()
  const { main } = await page({}, { hfFiles: () => slow.promise })
  press(draft().hf)
  fireEvent.change(draftRepo(), { target: { value: HF_REPO } })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  press(draft().none)
  await act(async () => {
    slow.resolve(reply(200, hfFilesBody()))
    await Promise.resolve()
  })
  await flush()
  expect(isClean(main)).toBe(true)
  expect(
    within(body()).queryByRole('group', { name: en('hf-quant-legend') }),
  ).toBeNull()
})
