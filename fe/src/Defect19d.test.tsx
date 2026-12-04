// Defect 19d (PLAN.md step 19): two model profile pages open at once. When the
// save of one of them is answered 409 model-profile-changed-elsewhere, the page
// keeps the user's unsaved edits on screen and reads the profile again (brief
// 41, slice 19d-F1: the rebase; the cases of the rebase are in Rebase41.test.tsx).
// The bff side is in crates/bff/tests/model_profile_save.rs.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const HASH = `#/profiles/model/${ID}`
const PUT = `/api/profiles/model/${ID}`
const MODE = en('model-profile-embedding-mode')

/** The page as read: Embedding mode on, revision r1. */
const AS_LOADED = { embeddings: 'true', pooling: 'mean' }

/** The 409 of a save whose section changed elsewhere since the read. */
const CONFLICT = () =>
  reply(409, { key: 'model-profile-changed-elsewhere', args: [] })

beforeEach(() => {
  startAt(HASH)
})

afterEach(() => {
  cleanup()
  startAt('')
})

/** Opens the page with `options` and waits for its h1 and the Assets card. */
async function loaded(options: BffOptions) {
  const bff = fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await within(main).findByRole('heading', {
    level: 3,
    name: en('model-profile-assets'),
  })
  return { bff, main }
}

function selectOf(main: HTMLElement, label: string): HTMLSelectElement {
  return within(main).getByRole('combobox', {
    name: label,
  }) as HTMLSelectElement
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

/** The save bar's status line, the one inside the bar. */
function status(main: HTMLElement): HTMLElement {
  const all = within(main)
    .queryAllByRole('status')
    .filter((s) => s.closest('.save-bar') !== null)
  expect(all, 'the save bar has its status line').toHaveLength(1)
  return all[0]!
}

test('19d.2 (brief 41 F1.1, F1.5): a 409 changed-elsewhere on Save keeps the unsaved edit on screen, reads the profile again once, and says save-rebased', async () => {
  const { bff, main } = await loaded({
    modelProfile: () =>
      reply(200, modelProfileDoc({}, { revision: 'r1', values: AS_LOADED })),
    modelProfileSave: CONFLICT,
  })

  // B's own edit: Embedding mode picked off, not yet saved.
  fireEvent.change(selectOf(main, MODE), { target: { value: 'false' } })
  expect(selectOf(main, MODE).value).toBe('false')

  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(1))

  // The page reads the profile again by itself: one GET after the PUT.
  await waitFor(() => expect(bff.to('GET', PUT)).toHaveLength(2))

  // The bar's alert says the rebase, with no Reload to press.
  await within(main).findByText(en('save-rebased'))
  const alert = within(main)
    .getByText(en('save-rebased'))
    .closest('[role="alert"]')
  expect(alert, 'the rebase is in a role="alert"').not.toBeNull()
  expect(
    within(main).queryByRole('button', { name: en('save-reload') }),
    'no Reload after a 409',
  ).toBeNull()

  // The user's edit is still on screen, and the page still says it is unsaved.
  expect(
    selectOf(main, MODE).value,
    'the input still holds the unsaved edit',
  ).toBe('false')
  expect(status(main).textContent).toBe(en('save-unsaved'))
})
