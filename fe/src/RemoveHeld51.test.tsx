// Brief 51 (fe/briefs/51-remove-held-source.md), slice CM7h-b: a held
// `model-url` or `docker-repo` gets a Remove action on the model profile page.
// "51.n" is the brief's criterion n. The new and changed texts are read through
// en(), which reads the EN mirror in test/bff.ts (`1a strings` pins that mirror
// against en_US.json). The layout criteria jsdom cannot draw (51.10's wrap and
// width, the place of the button in pixels) are left to the UX check.
//
// Assumptions the brief leaves open (named in the report): one press of Remove
// drops every held key of the two (both when both are held, 51.7); the page
// re-reads after a landed save; the Assets card is open on arrival, as NoHf49.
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
  MODEL_FILES,
  type BffOptions,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const OTHER_FILE = `${MODELS_DIR}/gemma/gemma-3-12b-it-Q4_K_M.gguf`
const URL_MODEL = 'https://example.test/model.gguf'
const DOCKER = 'ai/gemma3-1b'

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

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function sentValues(bff: Bff): Record<string, unknown> {
  expect(puts(bff), 'one save').toHaveLength(1)
  return (puts(bff)[0]!.body as { values: Record<string, unknown> }).values
}

const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const discardButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-discard') })
const isClean = (main: HTMLElement) =>
  saveButton(main).getAttribute('aria-disabled') === 'true'

/** The Model file combobox, its picker box (the div.source-picker around it). */
const modelBox = () =>
  within(body()).getByRole('combobox', {
    name: en('model-profile-model-file'),
  }) as HTMLInputElement
const pickerBox = () => modelBox().closest('div.source-picker') as HTMLElement

/** The held key's notice: the one `p.notice` first in the picker's box. */
const notice = () => pickerBox().querySelector<HTMLElement>('p.notice')

/** The Remove button of a held key, by its accessible name. */
const removeFor = (key: string) =>
  within(body()).getByRole('button', {
    name: en('model-source-other-remove', key),
  })
const noRemove = () =>
  within(body()).queryByRole('button', { name: /^Remove / })

/** The elements a control's aria-describedby names, in order. */
const described = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id))
    .filter((e): e is HTMLElement => e !== null)

async function pickIn(box: HTMLInputElement, text: string) {
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  const option = await within(body()).findByRole('option', {
    name: new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')),
  })
  fireEvent.click(option)
}

function typeTopK(main: HTMLElement, value: string) {
  // 108e.4b: a ticked Top-K draws its default words, no input: untick first.
  const topKBox = document.getElementById(
    'model-profile-top-k-box',
  ) as HTMLInputElement | null
  if (topKBox?.checked) fireEvent.click(topKBox)
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-K' }), {
    target: { value },
  })
}

// ── 51.1 When it shows ──────────────────────────────────────────────────────

test('51.1: a held model-url with no model: the notice leads the box and a secondary Remove button follows it, named Remove model-url', async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  const note = notice()!
  expect(note, 'a notice').not.toBeNull()
  expect(note.tagName, 'a paragraph').toBe('P')
  expect(note.classList.contains('notice'), 'a notice').toBe(true)
  expect(pickerBox().firstElementChild, 'first in the box').toBe(note)
  const button = removeFor('model-url')
  expect(button.tagName, 'a button').toBe('BUTTON')
  expect(button.getAttribute('type'), 'a button, not a submit').toBe('button')
  expect(button.classList.contains('secondary'), 'secondary').toBe(true)
  expect(button.textContent, 'its visible text').toBe(
    en('model-source-other-remove', 'model-url'),
  )
  expect(note.nextElementSibling, 'right after the notice').toBe(button)
})

test('51.1: the notice is no alert, and the Model file combobox describes itself with it', async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  const note = notice()!
  expect(note.getAttribute('role'), 'not role=alert').toBeNull()
  expect(note.closest('[role="alert"]')).toBeNull()
  expect(described(modelBox()).includes(note), 'described by the notice').toBe(
    true,
  )
})

test('51.1: a held docker-repo shows the same notice and a Remove docker-repo button', async () => {
  await page({ model: '', 'docker-repo': DOCKER })
  expect(notice(), 'the notice').not.toBeNull()
  removeFor('docker-repo')
})

test('51.1: the notice reads model-source-other with the key and its value', async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  expect(notice()!.textContent).toBe(
    en('model-source-other', 'model-url', URL_MODEL),
  )
})

test('51.1: a held model-url also shows with a model saved (whatever model holds)', async () => {
  await page({ 'model-url': URL_MODEL })
  expect(notice(), 'the notice').not.toBeNull()
  removeFor('model-url')
})

test('51.1: with hf-repo held the model-url gets no notice and no Remove (the hf-repo rule applies)', async () => {
  await page({ model: '', 'hf-repo': HF_REPO, 'model-url': URL_MODEL })
  expect(
    within(body()).queryByText(
      en('model-source-other', 'model-url', URL_MODEL),
    ),
    'no model-url notice',
  ).toBeNull()
  expect(noRemove(), 'no Remove button').toBeNull()
})

test('51.1: with neither key held there is no Remove button and no notice of a source', async () => {
  await page({ model: LISTED })
  expect(noRemove(), 'no Remove button').toBeNull()
  expect(body().querySelector('p.notice'), 'no notice').toBeNull()
})

// ── 51.3 Remove ─────────────────────────────────────────────────────────────

test('51.3: Remove sends nothing and takes the button away', async () => {
  const { bff } = await page({ model: '', 'model-url': URL_MODEL })
  press(removeFor('model-url'))
  await flush()
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  expect(noRemove(), 'the button is gone').toBeNull()
})

test('51.3: Remove keeps the notice in the same place, with its id, and reads the removed text', async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  const note = notice()!
  const id = note.id
  expect(id, 'the notice has an id').not.toBe('')
  press(removeFor('model-url'))
  const after = notice()!
  expect(after, 'the notice stays').not.toBeNull()
  expect(after.id, 'same id').toBe(id)
  expect(pickerBox().firstElementChild, 'same place, first in the box').toBe(
    after,
  )
  expect(after.textContent, 'the removed text').toBe(
    en('model-source-other-removed', 'model-url', URL_MODEL),
  )
  expect(described(modelBox()).includes(after), 'still described').toBe(true)
})

test('51.3: Remove marks the box changed and the combobox says Changed, not saved., after the notice', async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  press(removeFor('model-url'))
  expect(pickerBox().classList.contains('changed'), 'the box is marked').toBe(
    true,
  )
  const list = described(modelBox())
  const changed = list.find((e) => e.textContent === en('field-changed'))
  expect(changed, 'the changed text describes the combobox').toBeDefined()
  expect(
    list.indexOf(notice()!) < list.indexOf(changed!),
    'the notice before the changed text',
  ).toBe(true)
})

test('51.3: Remove leaves the page dirty: Save and Discard are enabled and the bar says unsaved', async () => {
  const { main } = await page({ model: '', 'model-url': URL_MODEL })
  press(removeFor('model-url'))
  expect(isClean(main), 'Save enabled').toBe(false)
  expect(
    within(main)
      .getByRole('button', { name: en('save-discard') })
      .hasAttribute('disabled'),
    'Discard enabled',
  ).toBe(false)
  expect(
    within(main).getByText(en('save-unsaved')),
    'the Save bar status',
  ).toBeTruthy()
})

test('51.3: Remove moves the focus to the Model file combobox', async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  press(removeFor('model-url'))
  expect(document.activeElement).toBe(modelBox())
})

// ── 51.4 A pick removes it too ──────────────────────────────────────────────

test('51.4: picking a file with the key held and Remove not pressed gives the removed state', async () => {
  const { main } = await page({ model: '', 'model-url': URL_MODEL })
  await pickIn(modelBox(), 'gemma-3-12b-it-Q4_K_M')
  expect(noRemove(), 'no Remove button').toBeNull()
  expect(pickerBox().classList.contains('changed'), 'the box is marked').toBe(
    true,
  )
  expect(isClean(main), 'dirty').toBe(false)
})

test('51.4: after a pick the focus stays inside the picker box', async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  await pickIn(modelBox(), 'gemma-3-12b-it-Q4_K_M')
  expect(pickerBox().contains(document.activeElement)).toBe(true)
})

// ── 51.5 Discard puts it back ───────────────────────────────────────────────

test('51.5: Discard after Remove brings back the notice and the Remove button, and leaves the page clean', async () => {
  const { main } = await page({ model: '', 'model-url': URL_MODEL })
  press(removeFor('model-url'))
  press(discardButton(main))
  await flush()
  expect(notice(), 'the notice is back').not.toBeNull()
  removeFor('model-url')
  expect(pickerBox().classList.contains('changed'), 'unmarked').toBe(false)
  expect(
    described(modelBox()).some((e) => e.textContent === en('field-changed')),
    'no changed text',
  ).toBe(false)
  expect(isClean(main), 'clean').toBe(true)
})

test('51.5: Discard after a pick brings the notice and the Remove button back too', async () => {
  const { main } = await page({ model: '', 'model-url': URL_MODEL })
  await pickIn(modelBox(), 'gemma-3-12b-it-Q4_K_M')
  press(discardButton(main))
  await flush()
  expect(notice(), 'the notice is back').not.toBeNull()
  removeFor('model-url')
  expect(isClean(main), 'clean').toBe(true)
})

// ── 51.6 Save with no model ─────────────────────────────────────────────────

test('51.6: Save with the removal pending and no file sends nothing: the 49.5 refusal, with the card opened', async () => {
  const { bff, main } = await page({ model: '', 'model-url': URL_MODEL })
  press(removeFor('model-url'))
  press(document.getElementById('model-profile-assets-toggle')!)
  expect(body().hasAttribute('hidden'), 'closed first').toBe(true)
  fireEvent.click(saveButton(main))
  await within(body()).findByText(en('field-error-pick-file'))
  expect(body().hasAttribute('hidden'), 'the card opened').toBe(false)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  expect(modelBox().getAttribute('aria-invalid')).toBe('true')
  expect(
    within(main)
      .getAllByRole('alert')
      .some((a) => a.textContent?.includes(en('save-invalid'))),
    'the bar alert',
  ).toBe(true)
  expect(document.activeElement).toBe(modelBox())
})

// ── 51.7 What Save sends ────────────────────────────────────────────────────

test('51.7: a pick with the removal pending sends model and "model-url": null', async () => {
  const { bff, main } = await page({ model: '', 'model-url': URL_MODEL })
  press(removeFor('model-url'))
  await pickIn(modelBox(), 'gemma-3-12b-it-Q4_K_M')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values.model).toBe(OTHER_FILE)
  expect('model-url' in values, 'the key is sent').toBe(true)
  expect(values['model-url'], 'as null').toBeNull()
})

test('51.7: with both keys held, one Remove sends "model-url": null and "docker-repo": null', async () => {
  const { bff, main } = await page({
    model: '',
    'model-url': URL_MODEL,
    'docker-repo': DOCKER,
  })
  press(removeFor('model-url'))
  await pickIn(modelBox(), 'gemma-3-12b-it-Q4_K_M')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-url'], 'model-url null').toBeNull()
  expect(values['docker-repo'], 'docker-repo null').toBeNull()
})

test('51.7: a save with a model saved and the removal pending sends "model-url": null without a new pick', async () => {
  const { bff, main } = await page({ 'model-url': URL_MODEL })
  press(removeFor('model-url'))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-url'], 'as null').toBeNull()
  expect('model' in values, 'no model sent for a save with no pick').toBe(false)
})

test('51.7: no removal pending: the body carries neither held key, and the manager 422 shows as 48.9', async () => {
  const { bff, main } = await page(
    { model: '', 'model-url': URL_MODEL },
    {
      modelProfileSave: () =>
        reply(422, { key: 'model-profile-download-key', args: [] }),
    },
  )
  typeTopK(main, '7')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(
      within(main)
        .getAllByRole('alert')
        .some((a) =>
          a.textContent?.includes(en('api-model-profile-download-key')),
        ),
    ).toBe(true),
  )
  const values = sentValues(bff)
  expect('model-url' in values, 'not sent').toBe(false)
  expect('docker-repo' in values, 'not sent').toBe(false)
})

test('51.7: after a save that lands the page re-reads, and the notice and the button are gone', async () => {
  let reads = 0
  const { bff, main } = await page(
    { model: '', 'model-url': URL_MODEL },
    {
      modelProfile: () => {
        reads += 1
        return reply(
          200,
          reads === 1
            ? modelProfileDoc(
                { model: '', 'model-url': URL_MODEL },
                { revision: 'r1' },
              )
            : modelProfileDoc({ model: OTHER_FILE }, { revision: 'r2' }),
        )
      },
    },
  )
  press(removeFor('model-url'))
  await pickIn(modelBox(), 'gemma-3-12b-it-Q4_K_M')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await waitFor(() => expect(reads, 'the page read again').toBeGreaterThan(1))
  await flush()
  expect(notice(), 'no notice').toBeNull()
  expect(noRemove(), 'no Remove button').toBeNull()
})

// ── 51.8 Closed card ────────────────────────────────────────────────────────

test('51.8: with the Assets card closed the toggle counts the Model file as one changed field', async () => {
  const { main } = await page({ model: '', 'model-url': URL_MODEL })
  press(removeFor('model-url'))
  press(document.getElementById('model-profile-assets-toggle')!)
  expect(body().hasAttribute('hidden'), 'closed').toBe(true)
  const toggle = document.getElementById('model-profile-assets-toggle')!
  expect(toggle.textContent, 'the count').toContain(en('card-changed', '1'))
  expect(main.contains(toggle)).toBe(true)
})

// ── 51.9 Keyboard and focus ─────────────────────────────────────────────────

test('51.9: Remove is a native button, and focus or hover on it does nothing', async () => {
  const { bff } = await page({ model: '', 'model-url': URL_MODEL })
  const button = removeFor('model-url')
  expect(button.tagName).toBe('BUTTON')
  fireEvent.focus(button)
  fireEvent.mouseEnter(button)
  fireEvent.mouseOver(button)
  await flush()
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  expect(removeFor('model-url'), 'still there').toBe(button)
})

test('51.9: in the open card the focus order is Remove, the Model file About, the combobox, then Browse', async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  const stops = [
    ...body().querySelectorAll<HTMLElement>(
      'button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled])',
    ),
  ]
  const remove = removeFor('model-url')
  const about = within(body()).getByRole('button', {
    name: `${en('field-about')} ${en('model-profile-model-file')}`,
  })
  const combo = modelBox()
  const browse = within(pickerBox()).getByRole('button', {
    name: 'Browse files for Model file',
  })
  const at = (el: HTMLElement) => stops.indexOf(el)
  expect(at(remove), 'Remove is a stop').toBeGreaterThan(-1)
  expect(stops[at(remove) + 1], 'the About toggle is the next stop').toBe(about)
  expect(at(about) < at(combo), 'About before the combobox').toBe(true)
  expect(at(combo) < at(browse), 'Browse after the combobox').toBe(true)
})
