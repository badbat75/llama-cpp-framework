// Brief 98 (S7wa, fe/briefs/98-strata-web-ui.md) criterion 98.6: the New instance
// profile form names each server profile option by name and, with two engines,
// its engine (engine-suffix); the New instance form sends the picked instance
// profile's engine, read from the list rows (98.B3), not a literal.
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
  ENGINES_ONE,
  ENGINES_TWO,
  en,
  fakeBff,
  startAt,
  stubDialog,
  type BffOptions,
  type InstanceProfile,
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

const SERVERS: ServerProfile[] = [
  {
    id: 'default',
    name: 'Default',
    engine: 'llama.cpp',
    tags: [],
    instance: null,
  },
  { id: 'edge', name: 'Edge', engine: 'strata', tags: [], instance: null },
]

const PROFILES: InstanceProfile[] = [
  {
    id: 'llama-ip',
    name: 'Llama profile',
    server: 'default',
    engine: 'llama.cpp',
    models: [],
    usedBy: [],
  },
  {
    id: 'strata-ip',
    name: 'Strata profile',
    server: 'edge',
    engine: 'strata',
    models: [],
    usedBy: [],
  },
]

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The texts of a select's options, the placeholder left out. */
function optionTexts(select: HTMLSelectElement, placeholder: string): string[] {
  return [...select.options]
    .map((o) => o.textContent ?? '')
    .filter((t) => t !== placeholder)
}

/** The New instance profile form, with its server select. */
async function instanceProfileForm(options: BffOptions) {
  startAt('#/profiles/instance')
  const bff = fakeBff({
    instanceProfiles: [],
    serverProfiles: SERVERS,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', {
    name: en('instance-profiles-new'),
  })
  press(within(main).getByRole('button', { name: en('instance-profiles-new') }))
  const form = await within(main).findByRole('form', {
    name: en('instance-profiles-new-title'),
  })
  const select = (await within(form).findByRole('combobox', {
    name: en('instance-profiles-column-server'),
  })) as HTMLSelectElement
  return { bff, select }
}

test('98 98.6: with two engines each server profile option of the New instance profile form is its name and engine', async () => {
  const { select } = await instanceProfileForm({ engines: ENGINES_TWO })
  await waitFor(() =>
    expect(optionTexts(select, en('instance-profile-server-choose'))).toEqual([
      en('engine-suffix', 'Default', 'llama.cpp'),
      en('engine-suffix', 'Edge', 'Strata'),
    ]),
  )
})

test('98 98.6: with llama.cpp alone the server profile options are the names alone', async () => {
  const { select } = await instanceProfileForm({ engines: ENGINES_ONE })
  await waitFor(() =>
    expect(optionTexts(select, en('instance-profile-server-choose'))).toEqual([
      'Default',
      'Edge',
    ]),
  )
})

test('98 98.6: the New instance form sends the engine of the picked instance profile row', async () => {
  startAt('#/')
  const bff = fakeBff({
    engines: ENGINES_TWO,
    instances: [],
    instanceProfiles: PROFILES,
    serverProfiles: SERVERS,
  })
  render(<App />)
  const main = screen.getByRole('main')
  press(await within(main).findByRole('button', { name: en('instances-new') }))
  const form = await within(main).findByRole('form', {
    name: en('instances-new-title'),
  })
  const select = (await within(form).findByRole('combobox', {
    name: en('instance-new-instance-profile'),
  })) as HTMLSelectElement
  const picked = en('engine-suffix', 'Strata profile', 'Strata')
  await waitFor(() =>
    expect(
      optionTexts(select, en('instance-new-instance-profile-choose')),
    ).toContain(picked),
  )
  const pick = [...select.options].find((o) => o.textContent === picked)!
  fireEvent.change(select, { target: { value: pick.value } })
  press(within(form).getByRole('button', { name: en('create-button') }))
  await waitFor(() => expect(bff.to('POST', '/api/instances')).toHaveLength(1))
  expect(
    (bff.to('POST', '/api/instances')[0]!.body as { engine?: string }).engine,
    'the picked row’s engine',
  ).toBe('strata')
})
