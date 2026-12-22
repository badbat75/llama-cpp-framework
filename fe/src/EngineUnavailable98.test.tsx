// Brief 98 (S7wa, fe/briefs/98-strata-web-ui.md) criterion 98.10: a profile of an
// engine that is no longer installed (its document says engineAvailable false):
// one Notice above the first card, every field disabled, no Save bar, Delete
// still there; the lists mark the row. The Strata field tables are 98b to 98d.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  ENGINES_ONE,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  instanceProfileReadBody,
  modelProfileDoc,
  reply,
  serverDoc,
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

/** The app at `hash` once its h1 is drawn; the Strata engine is not installed. */
async function page(hash: string, options: BffOptions) {
  startAt(hash)
  fakeBff({ engines: ENGINES_ONE, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 })
  return main
}

const STRATA_SERVER = () =>
  reply(200, serverDoc({}, { engine: 'strata', engineAvailable: false }))

test('98 98.10: a server profile of an engine not installed shows its Notice with the engine’s name', async () => {
  const main = await page('#/profiles/server/edge', {
    serverProfiles: [
      {
        id: 'edge',
        name: 'Edge',
        engine: 'strata',
        engineAvailable: false,
        tags: [],
        instance: null,
      } as ServerProfile,
    ],
    serverProfile: STRATA_SERVER,
  })
  await within(main).findByText(
    en('server-profile-engine-unavailable', 'Strata'),
  )
})

test('98 98.10: every field of the server profile form is drawn disabled when its engine is not installed', async () => {
  const main = await page('#/profiles/server/edge', {
    serverProfiles: [
      {
        id: 'edge',
        name: 'Edge',
        engine: 'strata',
        engineAvailable: false,
        tags: [],
        instance: null,
      } as ServerProfile,
    ],
    serverProfile: STRATA_SERVER,
  })
  await within(main).findByRole('button', { name: /delete/i })
  const fields = [
    ...main.querySelectorAll<HTMLInputElement>('input, select, textarea'),
  ]
  expect(fields.length, 'the form has fields').toBeGreaterThan(0)
  expect(
    fields
      .filter((f) => !f.disabled)
      .map((f) => f.getAttribute('name') ?? f.id),
    'no field is left enabled',
  ).toEqual([])
})

test('98 98.10: the Save bar is not drawn for a server profile of an engine not installed, and Delete stays', async () => {
  const main = await page('#/profiles/server/edge', {
    serverProfiles: [
      {
        id: 'edge',
        name: 'Edge',
        engine: 'strata',
        engineAvailable: false,
        tags: [],
        instance: null,
      } as ServerProfile,
    ],
    serverProfile: STRATA_SERVER,
  })
  await within(main).findByRole('button', { name: /delete/i })
  expect(
    within(main).queryByRole('button', { name: en('save-button') }),
    'no Save bar',
  ).toBeNull()
  expect(
    within(main).getByRole('button', { name: /delete/i }),
    'Delete stays',
  ).toBeTruthy()
})

test('98 98.10: a model profile of an engine not installed names the engine in its existing Notice', async () => {
  const main = await page('#/profiles/model/strata-a', {
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({}, { engine: 'strata', engineAvailable: false }),
      ),
  })
  await within(main).findByText(
    en('model-profile-engine-unavailable', 'Strata'),
  )
})

test('98 98.10: a configuration of an engine not installed draws its Notice', async () => {
  const main = await page('#/profiles/instance/strata-ip/models/strata-a', {
    serverProfiles: [
      {
        id: 'edge',
        name: 'Edge',
        engine: 'strata',
        engineAvailable: false,
        tags: [],
        instance: null,
      } as ServerProfile,
    ],
    instanceProfile: () =>
      reply(200, {
        ...instanceProfileReadBody([]),
        id: 'strata-ip',
        server: 'edge',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          {
            profile: 'strata-ip',
            server: 'edge',
            model: 'strata-a',
            engine: 'strata',
            engineAvailable: false,
          },
        ),
      ),
  })
  await within(main).findByText(en('entry-engine-unavailable', 'Strata'))
})

test('98 98.10: the server profiles list marks a row whose engine is not installed', async () => {
  startAt('#/profiles/server')
  fakeBff({
    engines: ENGINES_ONE,
    serverProfiles: [
      {
        id: 'edge',
        name: 'Edge',
        engine: 'strata',
        engineAvailable: false,
        tags: [],
        instance: null,
      } as ServerProfile,
    ],
  })
  render(<App />)
  const table = await screen.findByRole('table')
  expect(
    within(table).getByRole('row', { name: /Edge/ }).textContent,
    'the row says the engine is not available',
  ).toContain(en('model-profiles-engine-not-available', 'Strata'))
})

test('98 98.10: the instance profiles list marks a row whose engine is not installed', async () => {
  startAt('#/profiles/instance')
  const profiles: InstanceProfile[] = [
    {
      id: 'strata-ip',
      name: 'Edge',
      server: 'edge',
      engine: 'strata',
      engineAvailable: false,
      models: [],
      usedBy: [],
    },
  ]
  fakeBff({ engines: ENGINES_ONE, instanceProfiles: profiles })
  render(<App />)
  const table = await screen.findByRole('table')
  expect(
    within(table).getByRole('row', { name: /Edge/ }).textContent,
    'the row says the engine is not available',
  ).toContain(en('model-profiles-engine-not-available', 'Strata'))
})

// Reviewer defects (S7wa): the model page and the configuration page of an engine
// not installed. The Tags stay enabled (brief 98.10, amended 089c6f2c).
const isTagInput = (f: HTMLInputElement) =>
  /tag/i.test(f.getAttribute('aria-label') ?? '') ||
  /tag/i.test(f.labels?.[0]?.textContent ?? '')

const inSharedCard = (f: HTMLElement) =>
  f.closest('section.card')?.querySelector('#model-profile-card-sampling') !=
  null

test('98 98.10: a model profile of an engine not installed draws every field of its part disabled; the Tags and the shared settings stay, with their Save button', async () => {
  const main = await page('#/profiles/model/strata-a', {
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({}, { engine: 'strata', engineAvailable: false }),
      ),
  })
  await within(main).findByText(
    en('model-profile-engine-unavailable', 'Strata'),
  )
  const fields = [
    ...main.querySelectorAll<HTMLInputElement>('input, select, textarea'),
  ]
  expect(fields.length, 'the page has fields').toBeGreaterThan(0)
  expect(
    fields
      // Brief 121 (MP121.9): the shared card is no engine's part.
      .filter((f) => !isTagInput(f) && !f.disabled && !inSharedCard(f))
      .map((f) => f.getAttribute('name') ?? f.id),
    'no field but the Tags and the shared settings is left enabled',
  ).toEqual([])
  expect(
    fields.filter((f) => inSharedCard(f) && !f.disabled).length,
    'the shared settings stay editable',
  ).toBeGreaterThan(0)
  expect(
    within(main).getByRole('button', { name: en('save-button') }),
  ).toBeTruthy()
})

test('98 98.10: a configuration of an engine not installed disables its name and draws no Save button', async () => {
  const main = await page('#/profiles/instance/strata-ip/models/strata-a', {
    serverProfiles: [
      {
        id: 'edge',
        name: 'Edge',
        engine: 'strata',
        engineAvailable: false,
        tags: [],
        instance: null,
      },
    ],
    instanceProfile: () =>
      reply(200, {
        ...instanceProfileReadBody([]),
        id: 'strata-ip',
        server: 'edge',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          {
            profile: 'strata-ip',
            server: 'edge',
            model: 'strata-a',
            name: 'Strata shadow',
            engine: 'strata',
            engineAvailable: false,
          },
        ),
      ),
  })
  await within(main).findByText(en('entry-engine-unavailable', 'Strata'))
  const name = within(main).getByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  }) as HTMLInputElement
  expect(name.disabled, 'the configuration name is disabled').toBe(true)
  expect(
    within(main).queryByRole('button', { name: en('save-button') }),
    'no Save button',
  ).toBeNull()
})
