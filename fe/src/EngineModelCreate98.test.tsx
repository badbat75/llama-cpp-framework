// Brief 98 (S7wa, fe/briefs/98-strata-web-ui.md): the New model profile form with
// the engine choice. Criterion 98.5 (a Strata model profile: its two choices, its
// note, its body and where it opens) and the model body of 98.4 (the engine key
// only when the choice is not llama.cpp). The server form is Engines98.test.tsx.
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
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type ModelProfile,
} from './test/bff.ts'

const LIST_URL = '/api/profiles/model'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/profiles/model')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

function modelProfile(id: string, engine: string, model = ''): ModelProfile {
  return { id, engine, engineAvailable: true, enabled: true, model }
}

/** A llama.cpp profile and a Strata one, in the list's order. */
const LIST: ModelProfile[] = [
  modelProfile('Qwen3-27B', 'llama.cpp', '/m/qwen/Qwen3-27B-Q8_0.gguf'),
  modelProfile('strata-a', 'strata'),
]

/** The app at #/profiles/model with the table read, and the form open. */
async function openedForm(options: BffOptions = {}) {
  const bff = fakeBff({ modelProfiles: LIST, engines: ENGINES_TWO, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  fireEvent.click(
    within(main).getByRole('button', { name: en('model-profiles-new') }),
  )
  const form = await within(main).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
  return { bff, main, form }
}

/** The Engine choice's radio of `engine`, once the choice is drawn. */
async function engineRadio(
  form: HTMLElement,
  engine: string,
): Promise<HTMLInputElement> {
  const group = await within(form).findByRole('group', {
    name: en('create-engine'),
  })
  return within(group).getByRole('radio', {
    name: engine,
  }) as HTMLInputElement
}

function nameBox(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('textbox', {
    name: en('model-profile-name'),
  }) as HTMLInputElement
}

/** The copy select, its options read by their text (never their value). */
async function copySelect(form: HTMLElement): Promise<HTMLSelectElement> {
  return (await within(form).findByRole('combobox', {
    name: en('model-profile-copy-from'),
  })) as HTMLSelectElement
}

function pickByText(select: HTMLSelectElement, text: string) {
  const option = [...select.options].find((o) => o.textContent === text)
  expect(option, `an option named ${text}`).toBeDefined()
  fireEvent.change(select, { target: { value: option!.value } })
}

function creates(bff: { to(m: string, p: string): { body: unknown }[] }) {
  return bff.to('POST', LIST_URL)
}

test('98 98.5: with Strata chosen the form draws the two Strata choices and no llama.cpp source', async () => {
  const { form } = await openedForm()
  press(await engineRadio(form, 'Strata'))
  await within(form).findByRole('radio', { name: en('model-source-defaults') })
  expect(
    within(form).queryByRole('radio', { name: en('model-source-file') }),
    'no model file choice',
  ).toBeNull()
  expect(
    within(form).queryByRole('radio', { name: en('model-source-hf') }),
    'no Hugging Face choice',
  ).toBeNull()
})

test('98 98.5: with Strata chosen the form says where the files are named', async () => {
  const { form } = await openedForm()
  press(await engineRadio(form, 'Strata'))
  await within(form).findByText(en('model-profile-strata-note'))
})

test('98 98.5: the empty Strata profile is created with the engine and the name only', async () => {
  const { bff, form } = await openedForm()
  press(await engineRadio(form, 'Strata'))
  press(
    await within(form).findByRole('radio', {
      name: en('model-source-defaults'),
    }),
  )
  type(nameBox(form), 'edge')
  press(within(form).getByRole('button', { name: en('create-button') }))
  await waitFor(() => expect(creates(bff)).toHaveLength(1))
  expect(creates(bff)[0]!.body, 'engine and name only').toEqual({
    engine: 'strata',
    name: 'edge',
  })
})

test('98 98.5: a copy of a Strata model profile is created with the engine, the name and from', async () => {
  const { bff, form } = await openedForm()
  press(await engineRadio(form, 'Strata'))
  press(
    await within(form).findByRole('radio', { name: en('model-source-copy') }),
  )
  pickByText(await copySelect(form), 'strata-a')
  type(nameBox(form), 'edge')
  press(within(form).getByRole('button', { name: en('create-button') }))
  await waitFor(() => expect(creates(bff)).toHaveLength(1))
  expect(creates(bff)[0]!.body, 'engine, name and from').toEqual({
    engine: 'strata',
    name: 'edge',
    from: 'strata-a',
  })
})

test('98 98.5: a created Strata model profile opens its page', async () => {
  const { form } = await openedForm({
    modelProfileCreate: () => reply(201, { id: 'edge' }),
  })
  press(await engineRadio(form, 'Strata'))
  press(
    await within(form).findByRole('radio', {
      name: en('model-source-defaults'),
    }),
  )
  type(nameBox(form), 'edge')
  press(within(form).getByRole('button', { name: en('create-button') }))
  await waitFor(() =>
    expect(window.location.hash).toBe('#/profiles/model/edge'),
  )
})

test('98 98.4: with Strata chosen the copy select lists only the Strata model profiles', async () => {
  const { form } = await openedForm()
  press(await engineRadio(form, 'Strata'))
  press(
    await within(form).findByRole('radio', { name: en('model-source-copy') }),
  )
  const select = await copySelect(form)
  const offered = () =>
    [...select.options]
      .map((o) => o.textContent ?? '')
      .filter((t) => t === 'strata-a' || t === 'Qwen3-27B')
  await waitFor(() => expect(offered()).toEqual(['strata-a']))
})

test('98 98.4: a llama.cpp model create with the engine choice on sends no engine key', async () => {
  const { bff, form } = await openedForm()
  press(await engineRadio(form, 'llama.cpp'))
  press(
    await within(form).findByRole('radio', { name: en('model-source-copy') }),
  )
  pickByText(await copySelect(form), 'Qwen3-27B')
  type(nameBox(form), 'edge')
  press(within(form).getByRole('button', { name: en('create-button') }))
  await waitFor(() => expect(creates(bff)).toHaveLength(1))
  expect(
    Object.keys(creates(bff)[0]!.body as Record<string, unknown>),
    'no engine key for llama.cpp',
  ).not.toContain('engine')
})

/** The press of the test's focus-and-click, as a user gives it. */
function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** Typing into a text box. */
function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}
