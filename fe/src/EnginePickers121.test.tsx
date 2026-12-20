// Brief 121, slice NB8a (fe/briefs/121-one-model-profile.md), MP121.5: the readers of
// the model profile list use `engines` (api-contract.md "NB7"). The picker of an
// engine lists the profiles whose `engines` holds that engine; the Strata instance
// profile's Add lists, in its second optgroup (the prepare, brief 99), only the
// llama.cpp profiles with no Strata form.
//
// The rows carry the old `engine` as the bff fills it until NB8c (the first form's):
// the profile on both engines reads `engine: llama.cpp`, so a picker that reads
// `engine` puts it in the wrong group; the profile with no form reads llama.cpp too.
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
  instanceProfileReadBody,
  reply,
  startAt,
  stubDialog,
  type InstanceProfile,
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

const PROFILES: InstanceProfile[] = [
  {
    id: 'llama-ip',
    name: 'Default profile',
    server: 'default',
    engine: 'llama.cpp',
    models: [],
    usedBy: [],
  },
  {
    id: 'strata-ip',
    name: 'Edge profile',
    server: 'edge',
    engine: 'strata',
    models: [],
    usedBy: [],
  },
]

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

const LLAMA = { id: 'llama.cpp', available: true }
const STRATA = { id: 'strata', available: true }

function row(
  id: string,
  engines: Array<{ id: string; available: boolean }>,
): ModelProfile {
  const first = engines[0] ?? LLAMA
  return {
    id,
    name: id,
    engine: first.id,
    engineAvailable: first.available,
    usedBy: [],
    model: '',
    engines,
  }
}

/** On both engines, llama.cpp only, Strata only, and no form at all. */
const MODELS: ModelProfile[] = [
  row('Swift-Qwen4', [LLAMA, STRATA]),
  row('Qwen3-27B', [LLAMA]),
  row('strata-a', [STRATA]),
  row('orphan', []),
]

/** The texts of a select's options, the placeholder (empty value) left out. */
function offered(select: HTMLSelectElement): string[] {
  return [...select.options]
    .filter((o) => o.value !== '')
    .map((o) => o.textContent ?? '')
}

/** The options of one optgroup, by its label. */
function inGroup(select: HTMLSelectElement, label: string): string[] {
  const group = [...select.querySelectorAll('optgroup')].find(
    (g) => g.label === label,
  )
  return group === undefined
    ? []
    : [...group.querySelectorAll('option')].map((o) => o.textContent ?? '')
}

/** The instance profile page `id` on server `server`, its Add select opened. */
async function addSelect(id: string, server: string) {
  startAt(`#/profiles/instance/${id}`)
  fakeBff({
    engines: ENGINES_TWO,
    instanceProfile: () =>
      reply(200, { ...instanceProfileReadBody([]), id, server }),
    serverProfiles: SERVERS,
    instanceProfiles: PROFILES,
    modelProfiles: MODELS,
  })
  render(<App />)
  const main = screen.getByRole('main')
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  return (await within(main).findByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  })) as HTMLSelectElement
}

test('121 MP121.5: the Add of a llama.cpp instance profile lists the profiles whose engines hold llama.cpp, the one on both engines included, and neither a Strata-only one nor one with no engine', async () => {
  const select = await addSelect('llama-ip', 'default')
  await waitFor(() => expect(offered(select)).toContain('Qwen3-27B'))
  expect(offered(select)).toEqual(['Swift-Qwen4', 'Qwen3-27B'])
})

test('121 MP121.5: the Add of a Strata instance profile lists the profiles with a Strata form first (Ready for Strata), the one on both engines among them, and in the prepare group only the llama.cpp profiles with no Strata form', async () => {
  const select = await addSelect('strata-ip', 'edge')
  await waitFor(() =>
    expect(
      [...select.querySelectorAll('optgroup')].map((g) => g.label),
    ).toEqual([en('prepare-group-ready'), en('prepare-group-prepare')]),
  )
  expect(inGroup(select, en('prepare-group-ready')), 'ready').toEqual([
    'Swift-Qwen4',
    'strata-a',
  ])
  expect(
    inGroup(select, en('prepare-group-prepare')),
    'to prepare: llama.cpp, no Strata form',
  ).toEqual(['Qwen3-27B'])
})

test('121 MP121.5 (NB8a review): a row from a bff with no engines lands in the group of its engine: a strata row ready, a llama.cpp row to prepare', async () => {
  startAt('#/profiles/instance/strata-ip')
  fakeBff({
    engines: ENGINES_TWO,
    instanceProfile: () =>
      reply(200, {
        ...instanceProfileReadBody([]),
        id: 'strata-ip',
        server: 'edge',
      }),
    serverProfiles: SERVERS,
    instanceProfiles: PROFILES,
    modelProfilesRaw: true,
    modelProfiles: [
      {
        id: 'old-llama',
        name: 'old-llama',
        engine: 'llama.cpp',
        engineAvailable: true,
        usedBy: [],
        model: '',
      },
      {
        id: 'old-strata',
        name: 'old-strata',
        engine: 'strata',
        engineAvailable: true,
        usedBy: [],
        model: '',
      },
    ],
  })
  render(<App />)
  const main = screen.getByRole('main')
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  })) as HTMLSelectElement
  await waitFor(() =>
    expect(inGroup(select, en('prepare-group-ready'))).toEqual(['old-strata']),
  )
  expect(inGroup(select, en('prepare-group-prepare'))).toEqual(['old-llama'])
})
