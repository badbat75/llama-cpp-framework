// Brief 98 (S7wa, fe/briefs/98-strata-web-ui.md) criterion 98.8: the pickers list
// only the objects of their own engine. The instance page's Profile in use, the
// instance profile page's server select and its Add configuration picker.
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
  INSTANCES,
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

const MODELS: ModelProfile[] = [
  {
    id: 'Qwen3-27B',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    model: '',
  },
  {
    id: 'strata-a',
    engine: 'strata',
    engineAvailable: true,
    enabled: true,
    model: '',
  },
]

/** The texts of a select's options, the placeholder (empty value) left out. */
function offered(select: HTMLSelectElement): string[] {
  return [...select.options]
    .filter((o) => o.value !== '')
    .map((o) => o.textContent ?? '')
}

test('98 98.8: the Profile in use select of a Strata instance lists only Strata instance profiles', async () => {
  startAt('#/instances/strata-1')
  fakeBff({
    engines: ENGINES_TWO,
    instances: [
      {
        ...INSTANCES[0]!,
        id: 'strata-1',
        engine: 'strata',
        label: null,
        instanceProfile: 'strata-ip',
      },
    ],
    instanceProfiles: PROFILES,
    serverProfiles: SERVERS,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: en('run-stop') })
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-switch-label'),
  })) as HTMLSelectElement
  await waitFor(() => expect(offered(select)).toEqual(['Edge profile']))
})

test('98 98.8: the server select of a Strata instance profile lists only Strata server profiles', async () => {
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
  })
  render(<App />)
  const main = screen.getByRole('main')
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-server-switch-label'),
  })) as HTMLSelectElement
  await waitFor(() => expect(offered(select)).toEqual(['Edge']))
})

test('98 98.8: the Add configuration picker of a Strata instance profile lists only Strata model profiles', async () => {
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
    modelProfiles: MODELS,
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
  // Brief 99.1 amends 98.8 for this select: the Strata model profiles stay first
  // ("Ready for Strata"), then the llama.cpp ones ("Prepare for Strata, from llama.cpp").
  await waitFor(() =>
    expect(offered(select)).toEqual(['strata-a', 'Qwen3-27B']),
  )
  expect([...select.querySelectorAll('optgroup')].map((g) => g.label)).toEqual([
    en('prepare-group-ready'),
    en('prepare-group-prepare'),
  ])
})

// Reviewer defect (S7wa): an instance profile with no server is a llama.cpp one, so
// its pickers list only llama.cpp profiles on a two-engine node (brief 98.8).
test('98 98.8: an instance profile with no server lists only llama.cpp server profiles and llama.cpp model profiles', async () => {
  startAt('#/profiles/instance/no-server')
  fakeBff({
    engines: ENGINES_TWO,
    instanceProfile: () =>
      reply(200, {
        ...instanceProfileReadBody([]),
        id: 'no-server',
        server: '',
      }),
    serverProfiles: SERVERS,
    instanceProfiles: PROFILES,
    modelProfiles: MODELS,
  })
  render(<App />)
  const main = screen.getByRole('main')
  const servers = (await within(main).findByRole('combobox', {
    name: en('instance-profile-server-switch-label'),
  })) as HTMLSelectElement
  await waitFor(() => expect(offered(servers)).toEqual(['Default']))
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  const models = (await within(main).findByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  })) as HTMLSelectElement
  await waitFor(() => expect(offered(models)).toEqual(['Qwen3-27B']))
})
