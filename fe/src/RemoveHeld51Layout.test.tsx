// Brief 51 (fe/briefs/51-remove-held-source.md), slice CM7h-b: the layout
// criteria jsdom can check, the document order of the picker's box and the
// Remove button's place in it (51.2, design choice 1: a button beside the
// notice, not inside it). Pixel geometry (the 40 px height, the start edge, the
// width, the one-line label at 320 px) and the wrap of the URL are left to the
// UX check (fe/ux/check.js, `model-profile-other-held`).
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  MODELS_DIR,
  MODEL_FILES,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const URL_MODEL = 'https://example.test/model.gguf'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
  localStorage.clear()
})

async function page(values: Record<string, string>) {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { model: `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`, ...values },
          { revision: 'r1' },
        ),
      ),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await waitFor(() =>
    expect(document.getElementById('model-profile-assets-body')).not.toBeNull(),
  )
  return main
}

const body = () => document.getElementById('model-profile-assets-body')!

// ── 51.2 Its place ──────────────────────────────────────────────────────────

test("51.2: the Remove button is the picker box's second child, after the notice and before the Model file field", async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  const box = within(body())
    .getByRole('combobox', { name: en('model-profile-model-file') })
    .closest('div.source-picker') as HTMLElement
  const note = box.querySelector<HTMLElement>('p.notice')!
  const button = within(box).getByRole('button', {
    name: en('model-source-other-remove', 'model-url'),
  })
  const combo = within(box).getByRole('combobox', {
    name: en('model-profile-model-file'),
  })
  expect(box.children[0], 'the notice first').toBe(note)
  expect(box.children[1], 'the button second').toBe(button)
  expect(
    button.compareDocumentPosition(combo) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the Model file combobox follows the button',
  ).toBeTruthy()
})

test('51.2: the button is outside the notice, not a child of it', async () => {
  await page({ model: '', 'model-url': URL_MODEL })
  const note = document.querySelector<HTMLElement>(
    '#model-profile-assets-body p.notice',
  )!
  expect(note, 'the notice').not.toBeNull()
  expect(note.querySelector('button'), 'no button inside the notice').toBeNull()
  expect(note.tagName).toBe('P')
})

// ── 51.9 The About toggle stays in the label row (fe/DESIGN.md 5.2) ─────────

test('51.9: a plain model profile with no held key has its Model file About toggle in the label row, before the combobox', async () => {
  await page({})
  const combo = within(body()).getByRole('combobox', {
    name: en('model-profile-model-file'),
  })
  const about = within(body()).getByRole('button', {
    name: `${en('field-about')} ${en('model-profile-model-file')}`,
  })
  const row = about.parentElement!
  expect(row.contains(combo), 'the row holds no control').toBe(false)
  expect(
    about.compareDocumentPosition(combo) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the toggle before the combobox',
  ).toBeTruthy()
})
