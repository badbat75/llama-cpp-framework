// Brief 98 (S7wa, fe/briefs/98-strata-web-ui.md) criterion 98.7 (the engine line
// under a page's title and the engine as a list's name-cell line, by the engine
// rule) and the lists' and pages' absence of it on a llama.cpp-only node
// (98.11). Each absence test carries the same rule's two-engine control.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  ENGINES_ONE,
  ENGINES_TWO,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  instanceProfileReadBody,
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

/** The app at `hash` with the given reads; resolves when the h1 is drawn. */
async function page(hash: string, options: BffOptions) {
  startAt(hash)
  fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 })
  return main
}

/** Whether `el` comes after the page's h1 in the document. */
function afterHeading(main: HTMLElement, el: HTMLElement): boolean {
  const h1 = within(main).getByRole('heading', { level: 1 })
  return (
    (h1.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
  )
}

const SERVER_ROWS: ServerProfile[] = [
  {
    id: 'default',
    name: 'Default',
    engine: 'llama.cpp',
    tags: [],
    instance: null,
  },
  { id: 'edge', name: 'Edge', engine: 'strata', tags: [], instance: null },
]

// ── 98.7 The engine line on the pages ─────────────────────────────────

test('98 98.7: a server profile page draws its engine line after the h1 when two engines are installed', async () => {
  const main = await page('#/profiles/server/default', {
    engines: ENGINES_TWO,
    serverProfiles: SERVER_ROWS,
    serverProfile: () => reply(200, serverDoc({}, { engine: 'llama.cpp' })),
  })
  const line = await within(main).findByText(
    en('server-profile-engine', 'llama.cpp'),
  )
  expect(afterHeading(main, line), 'after the h1').toBe(true)
})

test('98 98.7 and 98.11: a llama.cpp server profile page draws no engine line on a llama.cpp-only node, and draws it once Strata is installed', async () => {
  const doc = () => reply(200, serverDoc({}, { engine: 'llama.cpp' }))
  const one = await page('#/profiles/server/default', {
    engines: ENGINES_ONE,
    serverProfiles: SERVER_ROWS,
    serverProfile: doc,
  })
  expect(
    within(one).queryByText(en('server-profile-engine', 'llama.cpp')),
    'no engine line on a llama.cpp-only node',
  ).toBeNull()
  cleanup()
  const two = await page('#/profiles/server/default', {
    engines: ENGINES_TWO,
    serverProfiles: SERVER_ROWS,
    serverProfile: doc,
  })
  await within(two).findByText(en('server-profile-engine', 'llama.cpp'))
})

test('98 98.7: an instance profile page draws its engine line after the h1', async () => {
  const main = await page('#/profiles/instance/strata-ip', {
    engines: ENGINES_TWO,
    serverProfiles: SERVER_ROWS,
    instanceProfile: () =>
      reply(200, {
        ...instanceProfileReadBody([]),
        id: 'strata-ip',
        server: 'edge',
      }),
  })
  const line = await within(main).findByText(
    en('instance-profile-engine', 'Strata'),
  )
  expect(afterHeading(main, line), 'after the h1').toBe(true)
})

test('98 98.7: a configuration page draws its engine line', async () => {
  const main = await page('#/profiles/instance/strata-ip/models/strata-a', {
    engines: ENGINES_TWO,
    serverProfiles: SERVER_ROWS,
    instanceProfile: () =>
      reply(200, {
        ...instanceProfileReadBody([]),
        id: 'strata-ip',
        server: 'default',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          {
            profile: 'strata-ip',
            server: 'default',
            model: 'strata-a',
            engine: 'strata',
          },
        ),
      ),
  })
  await within(main).findByText(en('entry-engine', 'Strata'))
})

test('98 98.7: a configuration whose entry names no engine is a llama.cpp configuration', async () => {
  const main = await page('#/profiles/instance/strata-ip/models/strata-a', {
    engines: ENGINES_TWO,
    serverProfiles: SERVER_ROWS,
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
          { profile: 'strata-ip', server: 'edge', model: 'strata-a' },
        ),
      ),
  })
  await within(main).findByText(en('entry-engine', 'llama.cpp'))
})

// ── 98.7 The engine as a list's second line ────────────────────────────

test('98 98.7: the server profiles list names each row’s engine in its name cell, with no Engine column', async () => {
  startAt('#/profiles/server')
  fakeBff({ engines: ENGINES_TWO, serverProfiles: SERVER_ROWS })
  render(<App />)
  const table = await screen.findByRole('table')
  expect(
    within(table).queryByRole('columnheader', {
      name: en('model-profiles-column-engines'),
    }),
    'no Engine column',
  ).toBeNull()
  expect(
    within(within(table).getByRole('row', { name: /Edge/ })).getByText(
      'Strata',
    ),
    'the engine is in the name cell',
  ).toBeTruthy()
})

test('98 98.7: the instance profiles list names each row’s engine in its name cell', async () => {
  startAt('#/profiles/instance')
  const profiles: InstanceProfile[] = [
    {
      id: 'strata-ip',
      name: 'Edge',
      server: 'default',
      engine: 'strata',
      models: [],
      usedBy: [],
    },
  ]
  fakeBff({
    engines: ENGINES_TWO,
    instanceProfiles: profiles,
    serverProfiles: SERVER_ROWS,
  })
  render(<App />)
  const table = await screen.findByRole('table')
  expect(
    within(within(table).getByRole('row', { name: /Edge/ })).getByText(
      'Strata',
    ),
    'the engine is in the name cell',
  ).toBeTruthy()
})

test('98 98.11: on a llama.cpp-only node the server profiles list shows no engine text', async () => {
  startAt('#/profiles/server')
  fakeBff({
    engines: ENGINES_ONE,
    serverProfiles: [
      {
        id: 'default',
        name: 'Default',
        engine: 'llama.cpp',
        tags: [],
        instance: null,
      },
    ],
  })
  render(<App />)
  const table = await screen.findByRole('table')
  expect(
    within(table).queryByText('llama.cpp'),
    'no engine line for a llama.cpp profile',
  ).toBeNull()
})
