// Brief 106c (fe/briefs/106-strata-web-follow-ups.md) criteria 106.21 and 106.22:
// with the engine Strata chosen and no Strata profile in the pool, the Start from
// fieldset of the New model profile form and of the New server profile form holds
// one radio and is not drawn. Names: `106 106.n:`. Green guards are marked `(guard)`.
// 106.23 (the UX states) is in fe/ux/check.js.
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

function modelRow(id: string, engine: string, model = ''): ModelProfile {
  return { id, engine, engineAvailable: true, enabled: true, model }
}
const LLAMA_MODELS = [
  modelRow('Qwen3-27B', 'llama.cpp', '/m/qwen/Qwen3-27B-Q8_0.gguf'),
]
const WITH_STRATA_MODEL = [...LLAMA_MODELS, modelRow('strata-a', 'strata')]

function serverRow(id: string, engine: string): ServerProfile {
  return { id, name: id, engine, port: 8580, tags: [], instance: null }
}
const LLAMA_SERVERS = [serverRow('default', 'llama.cpp')]
const WITH_STRATA_SERVER = [...LLAMA_SERVERS, serverRow('edge', 'strata')]

type Kind = {
  label: string
  hash: string
  opener: string
  title: string
  nameLabel: string
  first: string
  copy: string
  /** The pool options of the form, without and with a Strata profile. */
  without: BffOptions
  withStrata: BffOptions
  list: string
  copyFrom: string
  source: string
}
const KINDS: Kind[] = [
  {
    label: '106.21 model form',
    hash: '#/profiles/model',
    opener: 'model-profiles-new',
    title: 'model-profiles-new-title',
    nameLabel: 'model-profile-name',
    first: 'model-source-defaults',
    copy: 'model-source-copy',
    without: { modelProfiles: LLAMA_MODELS },
    withStrata: { modelProfiles: WITH_STRATA_MODEL },
    list: '/api/profiles/model',
    copyFrom: 'model-profile-copy-from',
    source: 'Qwen3-27B',
  },
  {
    label: '106.22 server form',
    hash: '#/profiles/server',
    opener: 'server-profiles-new',
    title: 'server-profiles-new-title',
    nameLabel: 'server-profile-name',
    first: 'model-source-defaults',
    copy: 'server-source-copy',
    without: { serverProfiles: LLAMA_SERVERS },
    withStrata: { serverProfiles: WITH_STRATA_SERVER },
    list: '/api/profiles/server',
    copyFrom: 'server-profile-copy-from',
    source: 'default',
  },
]

async function openForm(k: Kind, options: BffOptions) {
  startAt(k.hash)
  const bff = fakeBff({ engines: ENGINES_TWO, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table')
  press(within(main).getByRole('button', { name: en(k.opener as never) }))
  const form = await within(main).findByRole('form', {
    name: en(k.title as never),
  })
  const group = await within(form).findByRole('group', {
    name: en('create-engine'),
  })
  const radio = (name: string) =>
    within(group).getByRole('radio', { name }) as HTMLInputElement
  return { bff, form, radio }
}

const startFrom = (form: HTMLElement) =>
  within(form).queryByRole('group', { name: en('model-profile-start-from') })

for (const k of KINDS) {
  test(`106 ${k.label}: Strata chosen and no Strata profile in the pool draws no Start from fieldset, no legend, no radio`, async () => {
    const { form, radio } = await openForm(k, k.without)
    press(radio('Strata'))
    await waitFor(() => expect(radio('Strata').checked).toBe(true))
    expect(startFrom(form), 'no Start from group').toBeNull()
    expect(within(form).queryByText(en('model-profile-start-from'))).toBeNull()
    expect(
      within(form).queryByRole('radio', { name: en(k.first as never) }),
      'no empty-profile radio',
    ).toBeNull()
    expect(
      within(form).queryByRole('radio', { name: en(k.copy as never) }),
      'no copy radio',
    ).toBeNull()
  })

  test(`106 ${k.label} (guard): Create sends the engine and the name with no Start from`, async () => {
    const { bff, form, radio } = await openForm(k, k.without)
    press(radio('Strata'))
    fireEvent.change(
      within(form).getByRole('textbox', { name: en(k.nameLabel as never) }),
      { target: { value: 'edge' } },
    )
    press(within(form).getByRole('button', { name: en('create-button') }))
    await waitFor(() => expect(bff.to('POST', k.list)).toHaveLength(1))
    expect(bff.to('POST', k.list)[0]!.body).toEqual({
      engine: 'strata',
      name: 'edge',
    })
  })

  test(`106 ${k.label}: a copy chosen under llama.cpp is forgotten by the switch to Strata, so Create sends no from`, async () => {
    const { bff, form, radio } = await openForm(k, k.without)
    press(within(form).getByRole('radio', { name: en(k.copy as never) }))
    const select = (await within(form).findByRole('combobox', {
      name: en(k.copyFrom as never),
    })) as HTMLSelectElement
    const option = [...select.options].find((o) => o.textContent === k.source)
    expect(option, `an option named ${k.source}`).toBeDefined()
    fireEvent.change(select, { target: { value: option!.value } })
    press(radio('Strata'))
    await waitFor(() => expect(startFrom(form)).toBeNull())
    fireEvent.change(
      within(form).getByRole('textbox', { name: en(k.nameLabel as never) }),
      { target: { value: 'edge' } },
    )
    press(within(form).getByRole('button', { name: en('create-button') }))
    await waitFor(() => expect(bff.to('POST', k.list)).toHaveLength(1))
    expect(bff.to('POST', k.list)[0]!.body).toEqual({
      engine: 'strata',
      name: 'edge',
    })
  })

  test(`106 ${k.label} (guard): with a Strata profile in the pool the fieldset is drawn, the empty choice checked, the copy choice offered`, async () => {
    const { form, radio } = await openForm(k, k.withStrata)
    press(radio('Strata'))
    const group = await within(form).findByRole('group', {
      name: en('model-profile-start-from'),
    })
    expect(
      (
        within(group).getByRole('radio', {
          name: en(k.first as never),
        }) as HTMLInputElement
      ).checked,
    ).toBe(true)
    expect(
      within(group).getByRole('radio', { name: en(k.copy as never) }),
    ).toBeDefined()
  })

  test(`106 ${k.label}: the fieldset goes with the switch to Strata and comes back with llama.cpp, the focus staying on the engine radio`, async () => {
    const { form, radio } = await openForm(k, k.without)
    expect(startFrom(form), 'drawn for llama.cpp').not.toBeNull()
    press(radio('Strata'))
    await waitFor(() => expect(startFrom(form)).toBeNull())
    expect(document.activeElement).toBe(radio('Strata'))
    press(radio('llama.cpp'))
    await waitFor(() => expect(startFrom(form)).not.toBeNull())
    expect(document.activeElement).toBe(radio('llama.cpp'))
  })
}

test('106 106.21 (guard): the model form keeps the Strata note under the Name when the fieldset is gone', async () => {
  const { form, radio } = await openForm(KINDS[0]!, KINDS[0]!.without)
  press(radio('Strata'))
  await within(form).findByText(en('model-profile-strata-note'))
})

test('106 106.21 (guard): with llama.cpp the model form still has its two sources', async () => {
  const { form } = await openForm(KINDS[0]!, KINDS[0]!.without)
  expect(
    within(form).getByRole('radio', { name: en('model-source-file') }),
  ).toBeDefined()
  expect(
    within(form).getByRole('radio', { name: en('model-source-hf') }),
  ).toBeDefined()
})
