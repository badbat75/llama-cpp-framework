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
  HF_REPO,
  MODELS_DIR,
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

function fileBox(): HTMLInputElement {
  return within(body()).getByRole('combobox', {
    name: en('model-profile-model-file'),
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

// ── 22 E.1: where ───────────────────────────────────────────────────────────

test('22 E.1: the card’s intro reads the changed model-profile-assets-read-only, and the other rows stay read-only', async () => {
  await page({ model: LISTED })
  expect(
    within(
      document.getElementById('model-profile-card-assets')!.closest('section')!,
    ).getByText(
      'The Project URL cannot be changed here yet; it stays as the file has it. The Drafter follows the draft model picked above, and the N-gram drafters follow the boxes beside their names under Speculative decoding.',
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

test('22 E.2: a model the folder lists shows its file in the file box with no kept line', async () => {
  await page({ model: LISTED })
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

// ── 22 E.3: switching and the dirty state ───────────────────────────────────

test('22 E.3: picking another file makes the page dirty, and picking the saved file again makes it clean', async () => {
  const { main } = await page({ model: LISTED })
  await pickFile('gemma/gemma-3-12b-it-Q4_K_M.gguf')
  expect(isClean(main), 'another file is a change').toBe(false)
  await pickFile('qwen/Qwen3-27B-Q8_0.gguf')
  expect(isClean(main), 'the saved file again is clean').toBe(true)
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
    // The field's mark and the bar's alert land in the answer's renders, which
    // a later task may finish: wait for all three, then check each.
    await waitFor(() => {
      expect(body().hasAttribute('hidden'), 'the card opened').toBe(false)
      expect(target().getAttribute('aria-invalid')).toBe('true')
      expect(
        within(main)
          .getAllByRole('alert')
          .some((a) => a.textContent?.includes(en('save-refused', text))),
        'the bar says save-refused',
      ).toBe(true)
    })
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

test('22 E.2 (round 2): for a saved file the folder lists, the kept note is not shown while the folder is still loading', async () => {
  const gate = deferred()
  await page({ model: LISTED }, { modelFiles: () => gate.promise })
  await within(body()).findByText(en('model-files-loading'))
  expect(
    within(body()).queryAllByText(/Kept as saved: this file/),
    'not while the folder loads',
  ).toHaveLength(0)
  await act(async () => {
    gate.resolve(reply(200, modelFilesBody()))
  })
  await waitFor(() =>
    expect(within(body()).queryByText(en('model-files-loading'))).toBeNull(),
  )
  expect(
    within(body()).queryAllByText(/Kept as saved: this file/),
  ).toHaveLength(0)
})

test('22 E.2 (round 2, 2d.74): the file field shows the full saved path, not a shortened one', async () => {
  const long = `${MODELS_DIR}/qwen/a-very/deep/folder/of/models/Qwen3-27B-Q8_0.gguf`
  await page({ model: long })
  expect(fileBox().value).toBe(long)
})
