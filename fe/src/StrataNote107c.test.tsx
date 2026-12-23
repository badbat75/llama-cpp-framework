// Brief 107c (fe/briefs/107-strata-web-polish.md) criteria 107.17 and 107.18: the Strata note
// of the New model profile form sits in the Engine fieldset's control column, as a
// `p.field-hint` after the radios, and the fieldset's `aria-describedby` names it only while it
// is drawn. 107.19's measured half (left edges, tops, 320 px) is the `model-profiles-new-engine`
// state of fe/ux/check.js; its unit half (absent with llama.cpp, comes and goes, focus stays) is
// here. Names: `107 107.n:`. Green guards are marked `(guard)`.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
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
  ENGINES_TWO,
  en,
  fakeBff,
  startAt,
  stubDialog,
  type BffOptions,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

const LLAMA_MODELS: ModelProfile[] = [
  {
    id: 'Qwen3-27B',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    model: '/m/qwen/Qwen3-27B-Q8_0.gguf',
  },
]
const STRATA_MODEL: ModelProfile = {
  id: 'strata-a',
  engine: 'strata',
  engineAvailable: true,
  enabled: true,
  model: '',
}
const LLAMA_SERVERS: ServerProfile[] = [
  {
    id: 'default',
    name: 'default',
    engine: 'llama.cpp',
    port: 8580,
    tags: [],
    instance: null,
  },
]

async function openForm(
  hash: string,
  options: BffOptions,
  opener: string,
  title: string,
) {
  startAt(hash)
  fakeBff({ engines: ENGINES_TWO, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table')
  press(within(main).getByRole('button', { name: en(opener as never) }))
  const form = await within(main).findByRole('form', {
    name: en(title as never),
  })
  const group = await within(form).findByRole('group', {
    name: en('create-engine'),
  })
  const radio = (name: string) =>
    within(group).getByRole('radio', { name }) as HTMLInputElement
  return { form, group, radio }
}

const openModel = (options: BffOptions = { modelProfiles: LLAMA_MODELS }) =>
  openForm(
    '#/profiles/model',
    options,
    'model-profiles-new',
    'model-profiles-new-title',
  )

const NOTE = () => en('model-profile-strata-note')

test('107 107.17: with Strata checked the note is a p.field-hint inside the Engine fieldset control column, after the radios', async () => {
  const { form, group, radio } = await openModel()
  press(radio('Strata'))
  const note = await within(form).findByText(NOTE())
  expect(note.tagName).toBe('P')
  expect(note.classList.contains('field-hint')).toBe(true)
  expect(note.closest('fieldset')).toBe(group)
  const control = note.parentElement as HTMLElement
  expect(control.classList.contains('field-control')).toBe(true)
  expect(control.contains(radio('Strata'))).toBe(true)
  const last = [...control.querySelectorAll('input[type=radio]')].at(-1)!
  expect(
    last.compareDocumentPosition(note) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the note follows the last radio',
  ).toBeTruthy()
})

test('107 107.17: the note is no direct child of the form and no p.note is drawn', async () => {
  const { form, radio } = await openModel()
  press(radio('Strata'))
  await within(form).findByText(NOTE())
  // The form's own intro (model-profiles-new-note) is a p.note child and stays; only the Strata note moves.
  const direct = [...form.querySelectorAll(':scope > p.note')].map(
    (p) => p.textContent,
  )
  expect(direct).not.toContain(NOTE())
  const all = [...form.querySelectorAll('p')].filter(
    (p) => p.textContent === NOTE(),
  )
  expect(all.length, 'drawn once').toBe(1)
  expect(all[0]!.classList.contains('note')).toBe(false)
})

test('107 107.17: the Engine fieldset is described by the note while it is drawn, and by nothing otherwise', async () => {
  const { form, group, radio } = await openModel()
  expect(
    group.getAttribute('aria-describedby'),
    'llama.cpp: no description',
  ).toBeNull()
  press(radio('Strata'))
  const note = await within(form).findByText(NOTE())
  expect(note.id).not.toBe('')
  expect(group.getAttribute('aria-describedby')).toBe(note.id)
  expect(document.getElementById(note.id)).toBe(note)
  press(radio('llama.cpp'))
  await waitFor(() => expect(within(form).queryByText(NOTE())).toBeNull())
  expect(group.hasAttribute('aria-describedby')).toBe(false)
})

test('107 107.17: the radios keep their names', async () => {
  const { group, radio } = await openModel()
  press(radio('Strata'))
  await waitFor(() => expect(radio('Strata').checked).toBe(true))
  expect(
    within(group)
      .getAllByRole('radio')
      .map((r) => r.closest('label')?.textContent),
  ).toEqual(['llama.cpp', 'Strata'])
})

test('107 107.17: the server profile form passes no note', async () => {
  const { form, group, radio } = await openForm(
    '#/profiles/server',
    { serverProfiles: LLAMA_SERVERS },
    'server-profiles-new',
    'server-profiles-new-title',
  )
  press(radio('Strata'))
  await waitFor(() => expect(radio('Strata').checked).toBe(true))
  expect(within(form).queryByText(NOTE())).toBeNull()
  expect(group.hasAttribute('aria-describedby')).toBe(false)
  expect(group.querySelector('.field-hint')).toBeNull()
})

test('107 107.18: with Strata checked and nothing to copy the Start from group is absent, the note stays under the Engine radios and Create follows', async () => {
  const { form, group, radio } = await openModel()
  press(radio('Strata'))
  const note = await within(form).findByText(NOTE())
  expect(
    within(form).queryByRole('group', { name: en('model-profile-start-from') }),
  ).toBeNull()
  expect(group.contains(note)).toBe(true)
  const create = form.querySelector('#create-button') as HTMLElement
  expect(create).not.toBeNull()
  expect(
    note.compareDocumentPosition(create) & Node.DOCUMENT_POSITION_FOLLOWING,
    'Create follows the note',
  ).toBeTruthy()
})

test('107 107.18: with a Strata profile to copy the note is still in the Engine fieldset and Start from follows the fieldset', async () => {
  const { form, group, radio } = await openModel({
    modelProfiles: [...LLAMA_MODELS, STRATA_MODEL],
  })
  press(radio('Strata'))
  const note = await within(form).findByText(NOTE())
  expect(group.contains(note)).toBe(true)
  const start = await within(form).findByRole('group', {
    name: en('model-profile-start-from'),
  })
  expect(
    group.compareDocumentPosition(start) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

test('107 107.19: with llama.cpp checked the note is absent; Strata and back it comes and goes, the focus staying on the engine radio', async () => {
  const { form, radio } = await openModel()
  expect(within(form).queryByText(NOTE()), 'absent at open').toBeNull()
  press(radio('Strata'))
  await within(form).findByText(NOTE())
  await waitFor(() => expect(document.activeElement).toBe(radio('Strata')))
  press(radio('llama.cpp'))
  await waitFor(() => expect(within(form).queryByText(NOTE())).toBeNull())
  expect(document.activeElement).toBe(radio('llama.cpp'))
  press(radio('Strata'))
  await within(form).findByText(NOTE())
  await waitFor(() => expect(document.activeElement).toBe(radio('Strata')))
})

test('107 107.17: the note takes the whole control row and wraps anywhere (CSS read as text)', () => {
  const css = readFileSync(join(__dirname, 'index.css'), 'utf8')
  const rules = [...css.matchAll(/(?<=^|\})\s*([^{}@]+)\{([^{}]*)\}/g)].map(
    (m) => ({
      sel: m[1]!.replace(/\s+/g, ' ').trim(),
      body: m[2]!,
    }),
  )
  const mine = rules.filter((r) =>
    r.sel
      .split(',')
      .some((s) => /\.field-control\s*(>\s*)?\.field-hint$/.test(s.trim())),
  )
  expect(
    mine.length,
    'a rule for .field-control > .field-hint',
  ).toBeGreaterThan(0)
  const body = mine.map((r) => r.body).join(';')
  expect(body).toMatch(/flex-basis:\s*100%/)
  expect(body).toMatch(/min-width:\s*0/)
  expect(body).toMatch(/overflow-wrap:\s*anywhere/)
})
