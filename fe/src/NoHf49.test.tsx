// Brief 49 (fe/briefs/49-no-hf-on-the-profile-page.md), slice CM7e: the model
// profile page loses its Hugging Face choices. "49.n" is the brief's criterion
// n. The page picks files from the models folder only; a held download is
// shown, and Save drops it. The create form keeps its repo field (48.3 pins its
// hint, Downloads48a.test.tsx). The new texts are read through en(), which
// reads the EN mirror in test/bff.ts; the retired keys are checked against the
// strings file and the code.
//
// Assumptions the brief leaves open (named in the report): the Model file About
// is the button "About Model file", a held key is found by its notice's
// position in the box, and a clash line for hf-repo or hf-file uses the
// `field-changed-elsewhere` text of brief 41 with the fresh value.
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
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
import strings from './strings/en_US.json'
import {
  HF_REPO,
  MODELS_DIR,
  MODEL_FILES,
  type BffOptions,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
} from './test/bff.ts'
import { declOf, rulesOf } from './test/css.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const OTHER_FILE = `${MODELS_DIR}/gemma/gemma-3-12b-it-Q4_K_M.gguf`
const FRESH_FILE = `${MODELS_DIR}/deepseek/DeepSeek-R1-Q4_K_M.gguf`
const MM_FILE = `${MODELS_DIR}/Qwen3-27B-Q8_0-mmproj-BF16.gguf`
const DRAFT_FILE = `${MODELS_DIR}/qwen/Qwen3-27B-mtp-draft.gguf`
const URL = `https://huggingface.co/${HF_REPO}/resolve/main/mmproj-f16.gguf`
const DRAFT_REPO = `${HF_REPO}:Q4_K_M`
const OTHER_REPO = 'unsloth/Qwen3-8B-GGUF'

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

/** The page of a profile holding `values`, the Assets card open on arrival. */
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

const body = () => document.getElementById('model-profile-assets-body')!
const puts = (bff: Bff) => bff.calls.filter((c) => c.method === 'PUT')
const hfCalls = (bff: Bff) =>
  bff.calls.filter((c) => c.path.startsWith('/api/hf/'))

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function sentValues(bff: Bff): Record<string, unknown> {
  expect(puts(bff), 'one save').toHaveLength(1)
  return (puts(bff)[0]!.body as { values: Record<string, unknown> }).values
}

/** An empty value or a null removes the key (38 K.4). */
function emptied(values: Record<string, unknown>, key: string) {
  expect(key in values, `${key} is sent`).toBe(true)
  expect([null, ''], `${key} is empty`).toContain(values[key])
}

const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const isClean = (main: HTMLElement) =>
  saveButton(main).getAttribute('aria-disabled') === 'true'

/** The Model file combobox, its picker box (the div.source-picker around it). */
const modelBox = () =>
  within(body()).getByRole('combobox', {
    name: en('model-profile-model-file'),
  }) as HTMLInputElement
const pickerBox = () => modelBox().closest('div.source-picker') as HTMLElement
const group = (name: string) => within(body()).getByRole('group', { name })
const mmGroup = () => group('MMProj')
const draftGroup = () => group('Draft model')
const mmBox = () =>
  within(body()).getByRole('combobox', {
    name: 'MMProj file',
  }) as HTMLInputElement
const draftFileBox = () =>
  within(body()).getByRole('combobox', {
    name: 'Draft model file',
  }) as HTMLInputElement
const radios = (g: HTMLElement) =>
  within(g).getAllByRole('radio') as HTMLInputElement[]
const labelOf = (r: HTMLInputElement) =>
  r.labels?.[0]?.textContent?.trim() ?? ''
/** The elements a control's aria-describedby names, in order. */
const described = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id))
    .filter((e): e is HTMLElement => e !== null)
const alertTexts = (root: HTMLElement) =>
  [...root.querySelectorAll<HTMLElement>('[role="alert"]')].map((el) =>
    (el.textContent ?? '').replace(/\s+/g, ' ').trim(),
  )

async function pickIn(box: HTMLInputElement, text: string) {
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  const option = await within(body()).findByRole('option', {
    name: new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')),
  })
  fireEvent.click(option)
}

function typeTopK(main: HTMLElement, value: string) {
  // 108e.4b: a ticked Top-k draws its default words, no input: untick first.
  const topKBox = document.getElementById(
    'model-profile-top-k-box',
  ) as HTMLInputElement | null
  if (topKBox?.checked) fireEvent.click(topKBox)
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-k' }), {
    target: { value },
  })
}

const follows = (a: Node, b: Node) =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING)

// ── 49.1 ────────────────────────────────────────────────────────────────────

test('49.1: the Model file box holds no radio group and no legend: its combobox, Browse and About only', async () => {
  await page()
  const box = pickerBox()
  expect(box.querySelector('legend'), 'no legend').toBeNull()
  expect(box.querySelectorAll('input[type="radio"]'), 'no radio').toHaveLength(
    0,
  )
  within(box).getByRole('button', { name: 'Browse files for Model file' })
  within(box).getByRole('button', {
    name: `${en('field-about')} ${en('model-profile-model-file')}`,
  })
})

test('49.1: nothing in the Assets card names or opens Hugging Face: no radio, repo field, quants, Search or quant group', async () => {
  await page()
  const card = within(body())
  expect(card.queryByRole('radio', { name: en('model-source-hf') })).toBeNull()
  expect(card.queryByRole('textbox', { name: /Hugging Face/ })).toBeNull()
  expect(card.queryByRole('button', { name: en('hf-show-quants') })).toBeNull()
  expect(card.queryByRole('button', { name: /Search Hugging Face/ })).toBeNull()
  expect(card.queryByRole('group', { name: en('hf-quant-legend') })).toBeNull()
})

test('49.1: a pick that differs from the saved file marks the box and the combobox says Changed, not saved.', async () => {
  const { main } = await page()
  await pickIn(modelBox(), 'gemma-3-12b-it-Q4_K_M')
  expect(pickerBox().classList.contains('changed'), 'the box is marked').toBe(
    true,
  )
  expect(
    described(modelBox()).some((e) => e.textContent === en('field-changed')),
    'the changed text is in the combobox description',
  ).toBe(true)
  expect(isClean(main)).toBe(false)
})

const CLASHES: Array<[string, Record<string, string>, Record<string, string>]> =
  [
    ['model', { model: LISTED }, { model: FRESH_FILE }],
    [
      'hf-repo',
      { model: '', 'hf-repo': DRAFT_REPO },
      { model: '', 'hf-repo': OTHER_REPO },
    ],
    [
      'hf-file',
      { model: '', 'hf-repo': DRAFT_REPO, 'hf-file': 'Q4_K_M.gguf' },
      { model: '', 'hf-repo': DRAFT_REPO, 'hf-file': 'elsewhere.gguf' },
    ],
  ]

test.each(CLASHES)(
  '49.1: a clash line (brief 41) for %s sits under the Model file field',
  async (key, base, fresh) => {
    let reads = 0
    const { bff, main } = await page(base, {
      modelProfile: () => {
        reads += 1
        return reply(
          200,
          modelProfileDoc(reads === 1 ? base : fresh, {
            revision: reads === 1 ? 'r1' : 'r2',
          }),
        )
      },
      modelProfileSave: () =>
        reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
    })
    await pickIn(modelBox(), 'gemma-3-12b-it-Q4_K_M')
    fireEvent.click(saveButton(main))
    await waitFor(() => expect(reads).toBe(2))
    await flush()
    expect(puts(bff)).toHaveLength(1)
    const freshValue = Object.values(fresh).at(-1)!
    expect(
      described(modelBox()).some(
        (e) => e.textContent === en('field-changed-elsewhere', freshValue),
      ),
      `the ${key} clash line is in the combobox description`,
    ).toBe(true)
  },
)

// ── 49.2 ────────────────────────────────────────────────────────────────────

test('49.2: the MMProj group offers None and A projector file, the Draft model group None and A model file, in that order', async () => {
  await page({ model: '', 'hf-repo': DRAFT_REPO, 'mmproj-url': URL })
  expect(radios(mmGroup()).map(labelOf)).toEqual(['None', 'A projector file'])
  expect(radios(draftGroup()).map(labelOf)).toEqual(['None', 'A model file'])
  const card = within(body())
  expect(
    card.queryByRole('radio', { name: "From the model's repo" }),
  ).toBeNull()
  expect(card.queryByRole('radio', { name: en('model-source-hf') })).toBeNull()
  expect(card.queryByRole('group', { name: 'Repo file' })).toBeNull()
})

// ── 49.3 ────────────────────────────────────────────────────────────────────

test('49.3: the page sends no request to /api/hf in any state: a held repo, URL or draft repo, and each choice pressed', async () => {
  const { bff } = await page({
    model: '',
    'hf-repo': HF_REPO,
    'mmproj-url': URL,
    'hf-repo-draft': DRAFT_REPO,
  })
  press(radios(mmGroup())[1]!)
  press(radios(draftGroup())[1]!)
  press(
    within(body()).getByRole('button', { name: 'Browse files for Model file' }),
  )
  await flush()
  expect(hfCalls(bff), 'no Hugging Face read').toHaveLength(0)
})

// ── 49.4 ────────────────────────────────────────────────────────────────────

test('49.4: a held hf-repo with no model: the combobox is empty, the notice leads the box and the combobox describes itself with it', async () => {
  await page({ model: '', 'hf-repo': HF_REPO })
  expect(modelBox().value, 'empty').toBe('')
  const note = within(body()).getByText(en('model-source-download', HF_REPO))
  expect(note.tagName, 'a paragraph').toBe('P')
  expect(note.classList.contains('notice'), 'a notice').toBe(true)
  expect(pickerBox().firstElementChild, 'first in the box').toBe(note)
  expect(note.getAttribute('role'), 'not an alert').toBeNull()
  expect(note.closest('[role="alert"]')).toBeNull()
  expect(
    described(modelBox()).includes(note),
    'the combobox describes itself with the notice',
  ).toBe(true)
  expect(body().textContent, 'no kept line').not.toContain(
    en('model-file-kept'),
  )
})

// ── 49.5 ────────────────────────────────────────────────────────────────────

test('49.5: Save with no file picked sends nothing: the Model file field is marked, the bar says save-invalid, the card opens and the focus goes to the combobox', async () => {
  const { bff, main } = await page({ model: '', 'hf-repo': HF_REPO })
  press(document.getElementById('model-profile-assets-toggle')!)
  expect(body().hasAttribute('hidden'), 'closed first').toBe(true)
  typeTopK(main, '7')
  fireEvent.click(saveButton(main))
  await within(body()).findByText(en('field-error-pick-file'))
  expect(body().hasAttribute('hidden'), 'the card opened').toBe(false)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  expect(modelBox().getAttribute('aria-invalid')).toBe('true')
  expect(
    alertTexts(main).some((a) => a.includes(en('save-invalid'))),
    'the bar alert',
  ).toBe(true)
  await waitFor(() => expect(document.activeElement).toBe(modelBox()))
})

test('49.5: with a file picked the body holds model, hf-repo null and hf-file null when held', async () => {
  const { bff, main } = await page({
    model: '',
    'hf-repo': HF_REPO,
    'hf-file': 'Q4_K_M.gguf',
  })
  await pickIn(modelBox(), 'gemma-3-12b-it-Q4_K_M')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values.model).toBe(OTHER_FILE)
  emptied(values, 'hf-repo')
  emptied(values, 'hf-file')
})

// ── 50.7: a refusal shows its reason ────────────────────────────────────────

test('50.7: a refusal that focuses a control in a source picker scrolls the picker box to its top, then focuses the control with preventScroll', async () => {
  const { main } = await page({ model: '', 'hf-repo': HF_REPO })
  const calls: { kind: 'scroll' | 'focus'; el: Element; arg: unknown }[] = []
  Element.prototype.scrollIntoView = function (arg?: unknown) {
    calls.push({ kind: 'scroll', el: this, arg })
  }
  const focus = HTMLElement.prototype.focus
  HTMLElement.prototype.focus = function (opts?: FocusOptions) {
    calls.push({ kind: 'focus', el: this, arg: opts })
    focus.call(this, opts)
  }
  try {
    press(document.getElementById('model-profile-assets-toggle')!)
    typeTopK(main, '7')
    fireEvent.click(saveButton(main))
    await within(body()).findByText(en('field-error-pick-file'))
    const scroll = calls.findIndex(
      (c) => c.kind === 'scroll' && c.el === pickerBox(),
    )
    const focused = calls.findIndex(
      (c) => c.kind === 'focus' && c.el === modelBox(),
    )
    expect(
      scroll,
      'the picker box is scrolled into view',
    ).toBeGreaterThanOrEqual(0)
    expect(focused, 'the combobox is focused').toBeGreaterThanOrEqual(0)
    expect(scroll < focused, 'the scroll comes before the focus').toBe(true)
    expect(calls[scroll]!.arg, 'its top in view').toMatchObject({
      block: 'start',
    })
    expect(calls[focused]!.arg, 'the focus does not scroll').toMatchObject({
      preventScroll: true,
    })
  } finally {
    HTMLElement.prototype.focus = focus
  }
})

// ── 50.7 review D1 (WCAG 2.4.11) ─────────────────────────────────────────────

test('50.7 review D1: a refused save scrolls the picker box to its top, then the field wrapper that holds the control and its error to the nearest edge, then focuses with preventScroll', async () => {
  const { main } = await page({ model: '', 'hf-repo': HF_REPO })
  const calls: { kind: 'scroll' | 'focus'; el: Element; arg: unknown }[] = []
  Element.prototype.scrollIntoView = function (arg?: unknown) {
    calls.push({ kind: 'scroll', el: this, arg })
  }
  const focus = HTMLElement.prototype.focus
  HTMLElement.prototype.focus = function (opts?: FocusOptions) {
    calls.push({ kind: 'focus', el: this, arg: opts })
    focus.call(this, opts)
  }
  try {
    press(document.getElementById('model-profile-assets-toggle')!)
    typeTopK(main, '7')
    fireEvent.click(saveButton(main))
    const errorLine = await within(body()).findByText(
      en('field-error-pick-file'),
    )
    const box = pickerBox()
    const control = modelBox()
    const blockOf = (c: { arg: unknown }) =>
      (c.arg as { block?: string } | undefined)?.block
    const boxAt = calls.findIndex((c) => c.kind === 'scroll' && c.el === box)
    const nearestAt = calls.findIndex(
      (c) => c.kind === 'scroll' && blockOf(c) === 'nearest',
    )
    const focusAt = calls.findIndex(
      (c) => c.kind === 'focus' && c.el === control,
    )
    expect(boxAt, 'the box is scrolled to its top').toBeGreaterThanOrEqual(0)
    expect(
      nearestAt,
      'the field wrapper is scrolled to the nearest edge',
    ).toBeGreaterThanOrEqual(0)
    expect(focusAt, 'the control is focused').toBeGreaterThanOrEqual(0)
    const wrapper = calls[nearestAt]!.el
    expect(
      wrapper.contains(control) && wrapper.contains(errorLine),
      'the wrapper holds the control and its error line',
    ).toBe(true)
    expect(
      boxAt < nearestAt && nearestAt < focusAt,
      'box, wrapper, then focus',
    ).toBe(true)
    expect(calls[focusAt]!.arg, 'the focus does not scroll').toMatchObject({
      preventScroll: true,
    })
  } finally {
    HTMLElement.prototype.focus = focus
  }
})

// ── 50.7 review D1b: the card opens before the box scrolls ──────────────────

/** A refused save with the Assets card closed: the scrolls the refusal makes,
 *  each with whether the card's body was still hidden at that call. */
async function refusedClosed(
  values: Record<string, string>,
  refusal: { key: string; field: string },
) {
  const { bff, main } = await page(values, {
    modelProfileSave: () => reply(422, { ...refusal, args: [] }),
  })
  const scrolls: { el: Element; hidden: boolean | null }[] = []
  const scroll = Element.prototype.scrollIntoView
  Element.prototype.scrollIntoView = function () {
    scrolls.push({
      el: this,
      hidden:
        document
          .getElementById('model-profile-assets-body')
          ?.hasAttribute('hidden') ?? null,
    })
  }
  try {
    // The card is open by default for these values: its own toggle closes it.
    if (!body().hasAttribute('hidden'))
      press(document.getElementById('model-profile-assets-toggle')!)
    expect(body().hasAttribute('hidden'), 'the card is closed first').toBe(true)
    typeTopK(main, '7')
    fireEvent.click(saveButton(main))
    await waitFor(() => expect(puts(bff).length).toBeGreaterThan(0))
    await waitFor(() => expect(scrolls.length).toBeGreaterThan(0))
    return scrolls
  } finally {
    Element.prototype.scrollIntoView = scroll
  }
}

test('50.7 review D1b: a refusal on the model field with the Assets card closed opens the card before its box scrolls', async () => {
  const scrolls = await refusedClosed(
    {},
    { key: 'model-profile-model-not-listed', field: 'model' },
  )
  expect(
    scrolls.map((s) => s.hidden),
    'every scroll finds the card open',
  ).toSatisfy((h: (boolean | null)[]) => h.every((v) => v === false))
})

test('50.7 review D1c: a refusal on the projector with the Assets card closed opens the card before its box scrolls', async () => {
  const scrolls = await refusedClosed(
    {},
    { key: 'model-profile-projector-off', field: 'mmproj' },
  )
  expect(
    scrolls.map((s) => s.hidden),
    'every scroll finds the card open',
  ).toSatisfy((h: (boolean | null)[]) => h.every((v) => v === false))
})

test('50.7 review D1d: a refusal on the draft model with the Assets card closed opens the card before its box scrolls', async () => {
  const scrolls = await refusedClosed(
    {},
    { key: 'model-profile-model-not-listed', field: 'model-draft' },
  )
  expect(
    scrolls.map((s) => s.hidden),
    'every scroll finds the card open',
  ).toSatisfy((h: (boolean | null)[]) => h.every((v) => v === false))
})

// ── 49.6 and 49.7 ───────────────────────────────────────────────────────────

test('49.6: a held mmproj-url: None is checked, a muted line after the radios names the URL, the group describes itself with it, and the page is clean', async () => {
  const { main } = await page({ 'mmproj-url': URL })
  expect(radios(mmGroup())[0]!.checked, 'None checked').toBe(true)
  const line = within(mmGroup()).getByText(en('mmproj-download-dropped', URL))
  expect(line.tagName).toBe('P')
  expect(line.classList.contains('muted')).toBe(true)
  expect(line.classList.contains('after-radios')).toBe(true)
  expect(described(mmGroup()).includes(line), 'described').toBe(true)
  expect(isClean(main), 'the held key marks nothing').toBe(true)
})

test('49.7: a held hf-repo-draft: None is checked, a muted line after the radios names the repo, the group describes itself with it, and the page is clean', async () => {
  const { main } = await page({ 'hf-repo-draft': DRAFT_REPO })
  expect(radios(draftGroup())[0]!.checked, 'None checked').toBe(true)
  const line = within(draftGroup()).getByText(
    en('draft-download-dropped', DRAFT_REPO),
  )
  expect(line.tagName).toBe('P')
  expect(line.classList.contains('muted')).toBe(true)
  expect(line.classList.contains('after-radios')).toBe(true)
  expect(described(draftGroup()).includes(line), 'described').toBe(true)
  expect(isClean(main), 'the held key marks nothing').toBe(true)
})

// ── 49.8 ────────────────────────────────────────────────────────────────────

test('49.8: every save drops the held download keys: hf-file, mmproj-url, hf-repo-draft null, and spec-type keeps its n-gram entries only', async () => {
  const { bff, main } = await page({
    'hf-file': 'Q8_0.gguf',
    'mmproj-url': URL,
    'hf-repo-draft': DRAFT_REPO,
    'spec-type': 'ngram-mod,draft-mtp',
  })
  typeTopK(main, '7')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  for (const key of ['hf-file', 'mmproj-url', 'hf-repo-draft'])
    emptied(values, key)
  expect(values['spec-type'], 'the draft entry is dropped').toBe('ngram-mod')
})

test('49.8: a drafter file picked with a held hf-repo-draft sends model-draft with its draft entry, and the held key null', async () => {
  const { bff, main } = await page({
    'hf-repo-draft': DRAFT_REPO,
    'spec-type': 'ngram-mod',
  })
  press(radios(draftGroup())[1]!)
  await pickIn(draftFileBox(), 'mtp-draft')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-draft']).toBe(DRAFT_FILE)
  expect(String(values['spec-type']), 'its draft entry').toContain('draft-mtp')
  emptied(values, 'hf-repo-draft')
  expect('mmproj' in values, 'no projector pick').toBe(false)
})

test('49.8: a projector file picked with a held mmproj-url sends mmproj with the held URL null', async () => {
  const { bff, main } = await page({ 'mmproj-url': URL })
  press(radios(mmGroup())[1]!)
  await pickIn(mmBox(), 'mmproj-BF16')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values.mmproj).toBe(MM_FILE)
  emptied(values, 'mmproj-url')
})

test('49.8: after a save that lands the page reads again, and the lines of 49.4, 49.6 and 49.7 are gone', async () => {
  let saved = false
  const held = { 'mmproj-url': URL, 'hf-repo-draft': DRAFT_REPO }
  const { main } = await page(held, {
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          saved ? { model: LISTED } : { model: LISTED, ...held },
          { revision: saved ? 'r2' : 'r1' },
        ),
      ),
    modelProfileSave: () => {
      saved = true
      return reply(200, { revision: 'r2', running: false })
    },
  })
  expect(body().textContent).toContain(en('mmproj-download-dropped', URL))
  typeTopK(main, '7')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(body().textContent).not.toContain(
      en('mmproj-download-dropped', URL),
    ),
  )
  expect(body().textContent).not.toContain(
    en('draft-download-dropped', DRAFT_REPO),
  )
})

// ── 49.9 ────────────────────────────────────────────────────────────────────

test('49.9: a profile holding model-url keeps its notice above the Model file field, named by the combobox, with the new words', async () => {
  const URL_MODEL = 'https://example.test/model.gguf'
  await page({ model: '', 'model-url': URL_MODEL })
  const note = within(body()).getByText(
    en('model-source-other', 'model-url', URL_MODEL),
  )
  expect(note.tagName).toBe('P')
  expect(note.classList.contains('notice')).toBe(true)
  expect(pickerBox().firstElementChild).toBe(note)
  expect(described(modelBox()).includes(note)).toBe(true)
})

test('49.9: the manager refuses the save with model-profile-download-key, and its words show in the bar', async () => {
  const { main } = await page(
    { model: '', 'model-url': 'https://example.test/model.gguf' },
    {
      modelProfileSave: () =>
        reply(422, { key: 'model-profile-download-key', args: [] }),
    },
  )
  typeTopK(main, '7')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(
      alertTexts(main).some((a) =>
        a.includes(en('api-model-profile-download-key')),
      ),
    ).toBe(true),
  )
})

// ── 49.10 ───────────────────────────────────────────────────────────────────

test('49.10: model-profile-hf-repo-hint is out of the strings file and out of every source file', () => {
  expect(Object.keys(strings), 'strings/en_US.json').not.toContain(
    'model-profile-hf-repo-hint',
  )
  const dirs = [join(import.meta.dirname), join(import.meta.dirname, 'test')]
  const hits = dirs.flatMap((dir) =>
    readdirSync(dir)
      .filter((f) => /\.tsx?$/.test(f) && !/\.test\.tsx?$/.test(f))
      .filter((f) =>
        readFileSync(join(dir, f), 'utf8').includes(
          'model-profile-hf-repo-hint',
        ),
      ),
  )
  expect(hits, 'the source files that name it').toEqual([])
})

// ── 49.11 ───────────────────────────────────────────────────────────────────

const DROPPED_REFUSALS = [
  'model-profile-projector-not-in-repo',
  'model-profile-draft-not-in-repo',
  'model-profile-draft-needs-file',
  'model-profile-draft-is-model',
  'model-profile-draft-spec-type',
  'model-profile-bad-projector-url',
]

test.each(DROPPED_REFUSALS)(
  '49.11: a 422 %s is no answer the page can cause: the bar shows api-other',
  async (key) => {
    const { main } = await page(
      {},
      {
        modelProfileSave: () =>
          reply(422, { key, args: [LISTED], field: 'mmproj' }),
      },
    )
    typeTopK(main, '7')
    fireEvent.click(saveButton(main))
    await waitFor(() =>
      expect(
        alertTexts(main).some((a) => a.includes(en('api-other', key))),
        'the bar reads api-other with the key',
      ).toBe(true),
    )
  },
)

test('49.11: a 422 model-profile-projector-off keeps its words in the bar', async () => {
  const { main } = await page(
    {},
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'model-profile-projector-off',
          args: ['mmproj-url'],
          field: 'mmproj',
        }),
    },
  )
  typeTopK(main, '7')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(
      alertTexts(main).some((a) =>
        a.includes(en('api-model-profile-projector-off', 'mmproj-url')),
      ),
    ).toBe(true),
  )
})

// ── Focus order (2.4.3) ─────────────────────────────────────────────────────

test('focus order: the Model file combobox, its Browse, MMProj None and A projector file, then Draft model None and A model file', async () => {
  await page()
  const seq = [
    modelBox(),
    within(body()).getByRole('button', { name: 'Browse files for Model file' }),
    ...radios(mmGroup()),
    ...radios(draftGroup()),
  ]
  expect(seq).toHaveLength(6)
  for (let i = 1; i < seq.length; i++)
    expect(follows(seq[i - 1]!, seq[i]!), `${i}`).toBe(true)
})

// ── 49 D1: the held-URL line breaks anywhere ─────────────────────────────────
// The designer's review of CM7e (brief 49, D1): the muted line after the MMProj
// or Draft radios holds a URL with no break point, so at 320 px and 200 % text
// the page scrolls sideways. Its rule breaks it anywhere, as the other unbroken
// lines of the sheet do (Reflow.test.ts R1.1). Read as text: jsdom applies no
// sheet, so the width is the UX check's (fe/ux, the held states).
test('49 D1: the .source-picker .after-radios rule declares overflow-wrap: anywhere, once (brief 49 designer review D1)', () => {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const rules = rulesOf(css).filter(
    (r) => r.selector === '.source-picker .after-radios',
  )
  expect(rules.length, 'the top-level rule of the line').toBe(1)
  expect(declOf(rules[0]!.body, 'overflow-wrap')).toBe('anywhere')
})
