// Brief 22 (fe/briefs/22-model-sources.md, 22E, revised 2026-11-29): the source
// picker on the model profile page's Assets card. E.0 (one shared picker, 22C's
// tests unchanged) is the existing ModelProfilesNew* files passing as they
// are; E.1 to E.7 are pinned here, E.8 is `model-profile-source` and
// `model-profile-source-kept` of fe/ux/check.js. The Assets card is closed on a
// first arrival (K1), so most tests open it first, and the memory
// (`pai-cards:model-profile`) opens it on arrival where a test says so.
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
  hfFilesBody,
  MODELS_DIR,
  before,
  deferred,
  en,
  fakeBff,
  modelFilesBody,
  modelProfileDoc,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const OTHER = `${MODELS_DIR}/gemma/gemma-3-12b-it-Q4_K_M.gguf`
const OUTSIDE = '/elsewhere/odd-model.gguf'

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

type Opened = {
  bff: ReturnType<typeof fakeBff>
  main: HTMLElement
}

/** The page of the profile read with `values`; `open` leaves the Assets card
 * open on arrival through the memory. */
async function page(
  values: Record<string, string>,
  options: BffOptions = {},
  open = true,
): Promise<Opened> {
  startAt(`#/profiles/model/${ID}`)
  if (open) localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({
    modelProfile: () => reply(200, modelProfileDoc(values, { revision: 'r1' })),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await waitFor(() =>
    expect(document.getElementById('model-profile-card-assets')).not.toBeNull(),
  )
  return { bff, main }
}

const body = () => document.getElementById('model-profile-assets-body')!

function picker(): HTMLElement {
  return within(body()).getByRole('group', { name: 'Model' })
}

function radio(key: string): HTMLInputElement {
  return within(picker()).getByRole('radio', {
    name: en(key),
  }) as HTMLInputElement
}

function fileBox(): HTMLInputElement {
  return within(body()).getByRole('combobox', {
    name: en('model-profile-model-file'),
  }) as HTMLInputElement
}

function repoBox(): HTMLInputElement {
  return within(body()).getByRole('textbox', {
    name: en('model-profile-hf-repo'),
  }) as HTMLInputElement
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(el: HTMLElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

const folderReads = (bff: ReturnType<typeof fakeBff>) =>
  bff.to('GET', '/api/node/model-files')

/** The listings read: the route carries the repo in its query. */
const hfReads = (bff: ReturnType<typeof fakeBff>) =>
  bff.calls.filter(
    (c) => c.method === 'GET' && c.path.startsWith('/api/hf/files'),
  )

const puts = (bff: ReturnType<typeof fakeBff>) =>
  bff.calls.filter((c) => c.method === 'PUT')

function sentValues(bff: ReturnType<typeof fakeBff>): Record<string, unknown> {
  expect(puts(bff), 'one save').toHaveLength(1)
  return (puts(bff)[0]!.body as { values: Record<string, unknown> }).values
}

/** Picks the option of the listbox whose text holds `text`. */
async function pickFile(text: string) {
  const box = fileBox()
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  const option = await within(body()).findByRole('option', {
    name: new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')),
  })
  fireEvent.click(option)
}

function isClean(main: HTMLElement): boolean {
  return saveButton(main).getAttribute('aria-disabled') === 'true'
}

async function showQuants(repo: string) {
  type(repoBox(), repo)
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await within(body()).findByRole('group', { name: en('hf-quant-legend') })
}

// ── 22 E.1: where ───────────────────────────────────────────────────────────

test('22 E.1: the Assets card body holds a fieldset Model with the radios A model file and A Hugging Face repo and no copy radio, after the Engine row, and the Model file row of the list is gone', async () => {
  await page({ model: LISTED })
  const radios = within(picker()).getAllByRole('radio')
  expect(
    radios.map((r) => (r as HTMLInputElement).labels?.[0]?.textContent?.trim()),
  ).toEqual([en('model-source-file'), en('model-source-hf')])
  const engine = within(body()).getByText('Engine')
  expect(before(engine, picker()), 'after the Engine row').toBe(true)
  const terms = [...body().querySelectorAll('dt')].map((d) =>
    d.textContent?.trim(),
  )
  expect(terms, 'the Model file row is replaced by the picker').not.toContain(
    en('model-profile-model-file'),
  )
})

test('22 E.1: the card’s intro reads the changed model-profile-assets-read-only, and the other rows stay read-only', async () => {
  await page({ model: LISTED })
  expect(
    within(
      document.getElementById('model-profile-card-assets')!.closest('section')!,
    ).getByText(
      'The Project URL cannot be changed here yet; it stays as the file has it. The Drafter follows the draft model picked above, and the N-gram drafters follow the In use boxes under Speculative decoding.',
    ),
  ).not.toBeNull()
  expect(
    [...body().querySelectorAll('dt')].map((d) => d.textContent?.trim()),
    'Project URL, MMProj and the drafters stay as rows',
  ).toEqual(expect.arrayContaining([en('model-profile-project-url')]))
})

test('22 E.1: the card is closed on a first arrival and the folder is not read; opening the card reads it once', async () => {
  const { bff } = await page({ model: LISTED }, {}, false)
  expect(folderReads(bff), 'closed: no read').toHaveLength(0)
  press(document.getElementById('model-profile-assets-toggle')!)
  await waitFor(() => expect(folderReads(bff)).toHaveLength(1))
})

test('22 E.1: with the memory having the card open the folder is read on arrival', async () => {
  const { bff } = await page({ model: LISTED })
  await waitFor(() => expect(folderReads(bff)).toHaveLength(1))
})

// ── 22 E.2: the current values ──────────────────────────────────────────────

test('22 E.2: a model the folder lists is the file choice with that option picked and no kept line', async () => {
  await page({ model: LISTED })
  expect(radio('model-source-file').checked).toBe(true)
  expect(fileBox().value).toBe(LISTED)
  const box = fileBox()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  const selected = await within(body()).findAllByRole('option', {
    selected: true,
  })
  expect(selected.map((o) => o.textContent)).toEqual([
    expect.stringContaining('qwen/Qwen3-27B-Q8_0.gguf'),
  ])
  expect(
    within(body()).queryAllByText(/^Kept as saved: this file/),
  ).toHaveLength(0)
})

test('22 E.2: a model outside the folder shows its path with model-file-kept under it', async () => {
  await page({ model: OUTSIDE })
  expect(radio('model-source-file').checked).toBe(true)
  expect(fileBox().value).toBe(OUTSIDE)
  await within(body()).findByText(
    /Kept as saved: this file is not in the models folder/,
  )
})

test('22 E.2: a folder that cannot be read keeps the saved path, with the kept line and the folder’s failure', async () => {
  await page(
    { model: LISTED },
    { modelFiles: () => reply(503, { key: 'client-unavailable', args: [] }) },
  )
  expect(fileBox().value).toBe(LISTED)
  await within(body()).findByText(
    /Kept as saved: this file is not in the models folder/,
  )
  await within(body()).findByText(en('model-files-failed'))
})

// Amended by 40 F.2 and F.4 (brief 40, 19c-Fa): with a repo main model and no
// projector key, From the model's repo is checked by default, so the card reads
// the repo's files once on open (the old rule "no listing until Show quants" is
// superseded). The quant of the saved hf-file is still checked by Show quants.
test('22 E.2 (40 F.2, 40 F.4): an hf-repo alone is the repo choice with the saved text and hf-repo-kept, and one listing is fetched on open for the projector; the quant of the saved hf-file is then checked by Show quants and the kept line goes', async () => {
  const BF16 = HF_FILES.find((f) => f.tag === 'BF16')!
  const { bff } = await page({
    'hf-repo': BF16.value['hf-repo'],
    'hf-file': BF16.value['hf-file']!,
    model: '',
  })
  expect(radio('model-source-hf').checked).toBe(true)
  expect(repoBox().value).toBe(`${HF_REPO}:BF16`)
  within(body()).getByText('Kept as saved. Show quants to pick another quant.')
  await waitFor(() => expect(hfReads(bff)).toHaveLength(1))
  expect(hfReads(bff)[0]!.path, 'the hf-repo value, tag kept').toBe(
    `/api/hf/files?repo=${encodeURIComponent(BF16.value['hf-repo'])}`,
  )
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  const quants = await within(body()).findByRole('group', {
    name: en('hf-quant-legend'),
  })
  const checked = within(quants)
    .getAllByRole('radio')
    .filter((r) => (r as HTMLInputElement).checked)
  expect(checked).toHaveLength(1)
  expect((checked[0] as HTMLInputElement).labels?.[0]?.textContent).toContain(
    'BF16',
  )
  expect(
    within(body()).queryAllByText(
      'Kept as saved. Show quants to pick another quant.',
    ),
  ).toHaveLength(0)
})

test('22 E.2: a profile with both model and hf-repo is the file choice', async () => {
  await page({ model: LISTED, 'hf-repo': `${HF_REPO}:Q8_0` })
  expect(radio('model-source-file').checked).toBe(true)
  expect(radio('model-source-hf').checked).toBe(false)
})

test('22 E.2: with neither source no radio is checked, and a model-url leads the fieldset with model-source-other naming the key and its value', async () => {
  await page({ model: '', 'model-url': 'https://example.org/m.gguf' })
  expect(radio('model-source-file').checked).toBe(false)
  expect(radio('model-source-hf').checked).toBe(false)
  const notice = picker().querySelector('p.notice')
  expect(notice, 'a notice leads the fieldset').not.toBeNull()
  expect(notice!.textContent).toContain(
    'This profile loads its model from model-url = https://example.org/m.gguf, which this page cannot change.',
  )
  expect(
    picker().firstElementChild === notice || picker().children[1] === notice,
  ).toBe(true)
})

// ── 22 E.3: switching and the dirty state ───────────────────────────────────

test('22 E.3: switching to the Hugging Face repo and back shows the same file, kept line included, and leaves the page clean', async () => {
  const { main } = await page({ model: OUTSIDE })
  await within(body()).findByText(/Kept as saved: this file/)
  press(radio('model-source-hf'))
  press(radio('model-source-file'))
  expect(fileBox().value).toBe(OUTSIDE)
  within(body()).getByText(/Kept as saved: this file/)
  expect(isClean(main), 'switching away and back changes nothing').toBe(true)
})

test('22 E.3: picking another file makes the page dirty, and picking the saved file again makes it clean', async () => {
  const { main } = await page({ model: LISTED })
  await pickFile('gemma/gemma-3-12b-it-Q4_K_M.gguf')
  expect(isClean(main), 'another file is a change').toBe(false)
  await pickFile('qwen/Qwen3-27B-Q8_0.gguf')
  expect(isClean(main), 'the saved file again is clean').toBe(true)
})

test('22 E.3: Discard restores the saved value and the kept line, clears the typed filter and drops a quant list', async () => {
  const { main } = await page({ model: OUTSIDE })
  press(radio('model-source-hf'))
  await showQuants(HF_REPO)
  press(radio('model-source-file'))
  type(fileBox(), 'gemma')
  expect(isClean(main)).toBe(false)
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  expect(fileBox().value, 'the saved path').toBe(OUTSIDE)
  within(body()).getByText(/Kept as saved: this file/)
  press(radio('model-source-hf'))
  expect(
    within(body()).queryAllByRole('group', { name: en('hf-quant-legend') }),
    'the quant list is dropped',
  ).toHaveLength(0)
})

// ── 22 E.4: what Save sends ─────────────────────────────────────────────────

test('22 E.4: a picked file is sent as model with hf-repo and hf-file null for the ones the document holds', async () => {
  const { bff, main } = await page({
    model: LISTED,
    'hf-repo': `${HF_REPO}:Q8_0`,
    'hf-file': 'x.gguf',
  })
  await pickFile('gemma/gemma-3-12b-it-Q4_K_M.gguf')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values.model).toBe(OTHER)
  expect(values['hf-repo']).toBeNull()
  expect(values['hf-file']).toBeNull()
})

test('22 E.4: a picked quant is sent as hf-repo (and no hf-file when it has none and the document holds none) with model null for the one the document holds', async () => {
  const { bff, main } = await page({ model: LISTED })
  press(radio('model-source-hf'))
  await showQuants(HF_REPO)
  const q8 = within(body())
    .getAllByRole('radio')
    .find((r) =>
      (r as HTMLInputElement).labels?.[0]?.textContent?.startsWith('Q8_0'),
    )!
  press(q8)
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['hf-repo']).toBe(`${HF_REPO}:Q8_0`)
  expect('hf-file' in values, 'no hf-file: the quant has none').toBe(false)
  expect(values.model, 'the file source is cleared').toBeNull()
})

test('22 E.4: a profile with a kept value saves its other edits with no picker key sent', async () => {
  const { bff, main } = await page({ model: OUTSIDE, 'top-k': '20' })
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-K' }), {
    target: { value: '7' },
  })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['top-k']).toBe('7')
  for (const key of ['model', 'hf-repo', 'hf-file'])
    expect(key in values, `${key} is not sent`).toBe(false)
})

// ── 22 E.5: page checks ─────────────────────────────────────────────────────

test('22 E.5: the file choice with no file picked says field-error-pick-file at Save, marks the field, opens the Assets card, moves the focus to the field and sends nothing', async () => {
  const { bff, main } = await page({ model: OUTSIDE })
  type(fileBox(), 'typed, never picked')
  press(document.getElementById('model-profile-assets-toggle')!)
  expect(body().hasAttribute('hidden'), 'the card is closed').toBe(true)
  fireEvent.click(saveButton(main))
  await within(body()).findByText(en('field-error-pick-file'))
  expect(body().hasAttribute('hidden'), 'the card opened').toBe(false)
  expect(fileBox().getAttribute('aria-invalid')).toBe('true')
  expect(document.activeElement).toBe(fileBox())
  expect(puts(bff)).toHaveLength(0)
})

test('22 E.5: the Hugging Face choice with no quant checked says field-error-pick-quant at Save and sends nothing', async () => {
  const { bff, main } = await page({ model: LISTED })
  press(radio('model-source-hf'))
  fireEvent.click(saveButton(main))
  await within(body()).findByText(en('field-error-pick-quant'))
  expect(puts(bff)).toHaveLength(0)
})

// ── 22 E.6: errors ──────────────────────────────────────────────────────────

test('22 E.6: a folder listing that fails shows its line under the field, keeps the saved value, and the page still saves its other edits', async () => {
  const { bff, main } = await page(
    { model: OUTSIDE, 'top-k': '20' },
    { modelFiles: () => reply(503, { key: 'client-unavailable', args: [] }) },
  )
  await within(body()).findByText(en('model-files-failed'))
  expect(fileBox().value).toBe(OUTSIDE)
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-K' }), {
    target: { value: '7' },
  })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
})

const REFUSALS: [string, string, string[], string, () => HTMLElement][] = [
  [
    'model-profile-model-not-listed',
    'model',
    [OTHER],
    `${OTHER} is no longer in the models folder. Read the folder again and pick a file.`,
    () => fileBox(),
  ],
  [
    'model-profile-no-model',
    'model',
    [ID],
    en('api-model-profile-no-model', ID),
    () => fileBox(),
  ],
  [
    'model-profile-model-missing',
    'model',
    [ID, 'default', OTHER],
    en('api-model-profile-model-missing', ID, 'default', OTHER),
    () => fileBox(),
  ],
  [
    'model-profile-bad-source',
    'model',
    [ID],
    `Model profile ${ID} must name exactly one model: a file or a Hugging Face repo. Pick one of the two.`,
    () => fileBox(),
  ],
]

for (const [key, field, args, text, target] of REFUSALS) {
  test(`22 E.6: a 422 ${key} (field ${field}) opens the card, marks the field with its text and follows the save-refused rule`, async () => {
    const { main } = await page(
      { model: LISTED },
      { modelProfileSave: () => reply(422, { key, args, field }) },
    )
    await pickFile('gemma/gemma-3-12b-it-Q4_K_M.gguf')
    press(document.getElementById('model-profile-assets-toggle')!)
    fireEvent.click(saveButton(main))
    await within(body()).findByText(text)
    expect(body().hasAttribute('hidden'), 'the card opened').toBe(false)
    expect(target().getAttribute('aria-invalid')).toBe('true')
    expect(
      within(main)
        .getAllByRole('alert')
        .some((a) => a.textContent?.includes(en('save-refused', text))),
      'the bar says save-refused',
    ).toBe(true)
  })
}

test('22 E.6: a 422 model-profile-model-not-listed reads the folder again', async () => {
  const { bff, main } = await page(
    { model: LISTED },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'model-profile-model-not-listed',
          args: [OTHER],
          field: 'model',
        }),
    },
  )
  await pickFile('gemma/gemma-3-12b-it-Q4_K_M.gguf')
  const before0 = folderReads(bff).length
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(folderReads(bff).length).toBe(before0 + 1))
})

test('22 E.6: a 422 model-profile-file-not-listed (field hf-file) shows on the quants, and hf-repo-invalid (field hf-repo) under the repo field', async () => {
  for (const [key, args, field, text, where] of [
    [
      'model-profile-file-not-listed',
      [HF_REPO, 'x.gguf'],
      'hf-file',
      `x.gguf is no longer a file of ${HF_REPO}. Show quants again and pick one.`,
      () => within(body()).getByRole('group', { name: en('hf-quant-legend') }),
    ],
    [
      'hf-repo-invalid',
      [HF_REPO],
      'hf-repo',
      en('api-hf-repo-invalid', HF_REPO),
      () => repoBox().closest('.field') as HTMLElement,
    ],
  ] as const) {
    const { main } = await page(
      { model: LISTED },
      { modelProfileSave: () => reply(422, { key, args: [...args], field }) },
    )
    press(radio('model-source-hf'))
    await showQuants(HF_REPO)
    const q8 = within(body())
      .getAllByRole('radio')
      .find((r) =>
        (r as HTMLInputElement).labels?.[0]?.textContent?.startsWith('Q8_0'),
      )!
    press(q8)
    fireEvent.click(saveButton(main))
    await within(where()).findByText(text)
    cleanup()
    startAt(`#/profiles/model/${ID}`)
  }
})

test('22 E.6: a 503 hf-unreachable on Save is the save bar’s alert with its api-hf text, nothing in the picker marked, the edits kept', async () => {
  const { main } = await page(
    { model: LISTED },
    {
      modelProfileSave: () => reply(503, { key: 'hf-unreachable', args: [] }),
    },
  )
  await pickFile('gemma/gemma-3-12b-it-Q4_K_M.gguf')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(
      within(main)
        .getAllByRole('alert')
        .some((a) => a.textContent?.includes(en('api-hf-unreachable'))),
    ).toBe(true),
  )
  expect(picker().querySelectorAll('[aria-invalid="true"]')).toHaveLength(0)
  expect(fileBox().value, 'the edit stays').toBe(OTHER)
})

// ── 22 E.7: the summary line ────────────────────────────────────────────────

test('22 E.7: the summary names the model’s file name, or the hf-repo when model is empty, and the no-model line only when both are empty', async () => {
  for (const [values, want] of [
    [{ model: LISTED }, 'Engine llama.cpp, model Qwen3-27B-Q8_0.gguf'],
    [
      { model: '', 'hf-repo': `${HF_REPO}:Q8_0` },
      `Engine llama.cpp, model ${HF_REPO}:Q8_0`,
    ],
    [{ model: '', 'hf-repo': '' }, 'Engine llama.cpp, no model file'],
  ] as const) {
    await page({ ...values })
    expect(
      document.querySelector('p.model-profile-summary')?.textContent,
      JSON.stringify(values),
    ).toBe(want)
    cleanup()
  }
})

// ── 22E round 2: a read that goes stale, and two nits ───────────────────────

const HF_GATE_FILES = () => reply(200, hfFilesBody())

async function pending(values: Record<string, string>) {
  const gate = deferred()
  const r = await page(values, { hfFiles: () => gate.promise })
  press(radio('model-source-hf'))
  type(repoBox(), HF_REPO)
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await waitFor(() => expect(hfReads(r.bff)).toHaveLength(1))
  return { ...r, gate }
}

const quantGroup = () =>
  within(body()).queryAllByRole('group', { name: en('hf-quant-legend') })

test('22 E.3 (round 2): editing the repo field while Show quants is read keeps the typed text when the answer lands, shows no quants, and leaves the page as the edit left it', async () => {
  const { gate } = await pending({ model: LISTED })
  type(repoBox(), 'other/repo')
  await act(async () => {
    gate.resolve(HF_GATE_FILES())
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(repoBox().value, 'the typed text stays').toBe('other/repo')
  expect(quantGroup(), 'no quants appear').toHaveLength(0)
  expect(
    within(body())
      .getByRole('button', { name: en('hf-show-quants') })
      .getAttribute('aria-disabled'),
    'Show quants can be pressed again',
  ).not.toBe('true')
})

test('22 E.3 (round 2): Discard pressed while Show quants is read leaves the page clean and the quants unshown once the answer lands', async () => {
  const { main, gate } = await pending({ model: LISTED, 'top-k': '20' })
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-K' }), {
    target: { value: '7' },
  })
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  await act(async () => {
    gate.resolve(HF_GATE_FILES())
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(quantGroup(), 'the quants are not shown').toHaveLength(0)
  expect(isClean(main), 'the page is clean').toBe(true)
  expect(fileBox().value, 'the saved file is back').toBe(LISTED)
})

test('22 E.3 (round 2): switching to the file source while Show quants is read, the answer changes nothing', async () => {
  const { main, gate } = await pending({ model: LISTED })
  press(radio('model-source-file'))
  await act(async () => {
    gate.resolve(HF_GATE_FILES())
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(radio('model-source-file').checked).toBe(true)
  expect(fileBox().value).toBe(LISTED)
  expect(isClean(main), 'the page is clean').toBe(true)
  press(radio('model-source-hf'))
  expect(
    quantGroup(),
    'no quants appear after switching back either',
  ).toHaveLength(0)
})

test('22 E.2 (round 2): for a saved file the folder lists, the kept note is not shown while the folder is still loading', async () => {
  const gate = deferred()
  await page({ model: LISTED }, { modelFiles: () => gate.promise })
  expect(
    within(body()).queryAllByText(/Kept as saved: this file/),
    'not while the folder loads',
  ).toHaveLength(0)
  await act(async () => {
    gate.resolve(reply(200, modelFilesBody()))
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(
    within(body()).queryAllByText(/Kept as saved: this file/),
  ).toHaveLength(0)
})

test('22 E.2 (round 2, 2d.74): the file field shows the full saved path, not a shortened one', async () => {
  const long = `${MODELS_DIR}/qwen/a-very/deep/folder/of/models/Qwen3-27B-Q8_0.gguf`
  await page({ model: long })
  expect(fileBox().value).toBe(long)
})

test('22 E.3 (round 3): switching to the file source while Show quants is read clears the status line: when the answer has landed and the repo choice is shown again it no longer says it is reading', async () => {
  const { gate } = await pending({ model: LISTED })
  within(body()).getByText(en('hf-quants-loading', HF_REPO))
  press(radio('model-source-file'))
  await act(async () => {
    gate.resolve(HF_GATE_FILES())
    await new Promise((r) => setTimeout(r, 0))
  })
  press(radio('model-source-hf'))
  expect(
    within(body()).queryAllByText(en('hf-quants-loading', HF_REPO)),
    'the reading line is cleared, not stuck',
  ).toHaveLength(0)
  expect(
    within(body())
      .getByRole('button', { name: en('hf-show-quants') })
      .getAttribute('aria-disabled'),
    'Show quants can be pressed again',
  ).not.toBe('true')
})

// ── 33 E3: a refused repo in the download fields ────────────────────────────

/** The repo the check does not show (E3.1): the words of section 4 (changed). */
const UNAVAILABLE = (): Response =>
  reply(404, { key: 'hf-repo-unavailable', args: [HF_REPO] })

const UNAVAILABLE_TEXT =
  'Hugging Face did not show the repo ' +
  HF_REPO +
  '. Check the name. If it is gated, the account connected to this node must have accepted its terms on Hugging Face; private repos cannot be added.'

const HINT_TEXT =
  "The repo as owner/name, such as ggml-org/gemma-3-1b-it-GGUF, or its huggingface.co address. Show quants lists its GGUF files: pick one. The instance downloads it the first time it loads this profile. Gated repos need the Hugging Face account connected on this node's page; private repos cannot be listed."

/** Types the repo and presses Show quants; the answer is the refusal. */
async function refusedRepo() {
  press(radio('model-source-hf'))
  type(repoBox(), HF_REPO)
  const show = within(body()).getByRole('button', {
    name: en('hf-show-quants'),
  })
  press(show)
  await within(body()).findByRole('alert')
  return show
}

const gatedLine = (): HTMLElement | null => body().querySelector('p.hf-gated')

test('33 E3.1: a refused repo says the section 4 words in the alert, the hint says the gated sentence, and the focus stays on Show quants', async () => {
  await page({ model: OUTSIDE }, { hfFiles: UNAVAILABLE })
  const show = await refusedRepo()
  expect(within(body()).getByRole('alert').textContent).toBe(UNAVAILABLE_TEXT)
  expect(document.activeElement, 'the focus stays on Show quants').toBe(show)
  within(body()).getByText(HINT_TEXT)
})

test("33 E3.2: a refused repo adds a p.hf-gated after Show quants with two links in a new tab: the checked repo on Hugging Face, then the node's page (34 NL.9)", async () => {
  await page({ model: OUTSIDE }, { hfFiles: UNAVAILABLE })
  const show = await refusedRepo()
  const gated = gatedLine()
  expect(gated, 'the gated line').not.toBeNull()
  expect(
    show.compareDocumentPosition(gated!) & Node.DOCUMENT_POSITION_FOLLOWING,
    'after Show quants',
  ).toBeTruthy()
  const links = gated!.querySelectorAll('a')
  expect(links.length).toBe(2)
  expect(links[0]!.textContent).toBe(en('hf-repo-open', HF_REPO))
  expect(links[0]!.getAttribute('href')).toBe(
    `https://huggingface.co/${HF_REPO}`,
  )
  expect(links[1]!.textContent).toBe(en('hf-repo-account'))
  expect(links[1]!.getAttribute('href')).toBe('#/node')
  for (const link of Array.from(links)) {
    expect(link.getAttribute('target')).toBe('_blank')
    expect(link.getAttribute('rel')?.split(' ')).toEqual(
      expect.arrayContaining(['noopener', 'noreferrer']),
    )
  }
  expect(
    within(
      body().querySelector('[role="alert"]') as HTMLElement,
    ).queryAllByRole('link'),
    'no link inside the alert',
  ).toHaveLength(0)
})

test('33 E3.3: the gated line goes at an edit of the repo field', async () => {
  await page({ model: OUTSIDE }, { hfFiles: UNAVAILABLE })
  await refusedRepo()
  expect(gatedLine()).not.toBeNull()
  type(repoBox(), 'ggml-org/other-GGUF')
  expect(gatedLine(), 'gone at the edit').toBeNull()
})

test('33 E3.3: the gated line goes at the next press of Show quants, before its answer', async () => {
  await page({ model: OUTSIDE }, { hfFiles: UNAVAILABLE })
  const show = await refusedRepo()
  expect(gatedLine()).not.toBeNull()
  press(show)
  expect(gatedLine(), 'gone at the next press').toBeNull()
})

test('33 E3.3: the gated line goes when the source is switched', async () => {
  await page({ model: OUTSIDE }, { hfFiles: UNAVAILABLE })
  await refusedRepo()
  expect(gatedLine()).not.toBeNull()
  press(radio('model-source-file'))
  expect(gatedLine(), 'gone at a switch of source').toBeNull()
})

test('33 E3.4: after a refusal nothing reads again by itself; a press of Show quants lists the quants', async () => {
  let answers = 0
  const bff = (
    await page(
      { model: OUTSIDE },
      {
        hfFiles: () => {
          answers += 1
          return answers === 1 ? UNAVAILABLE() : reply(200, hfFilesBody())
        },
      },
    )
  ).bff
  await refusedRepo()
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(hfReads(bff).length, 'no retry by itself').toBe(1)
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await within(body()).findByRole('group', { name: en('hf-quant-legend') })
  expect(hfReads(bff).length).toBe(2)
})
