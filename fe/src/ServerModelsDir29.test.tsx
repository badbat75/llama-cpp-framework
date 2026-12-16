// The server profile page without the models folder (fe/briefs/29-models-dir.md,
// criteria F3c.3, F3c.4 and F3c.6): the folder is the node's, so the page has no
// field for it, the save sends no ModelsDir, and the Snapshot folder keeps its
// label and its placeholders. The save's 422 on ModelsDir (F3c.5) is in
// ServerSave.test.tsx.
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
  en,
  fakeBff,
  reply,
  serverDoc,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const PUT = ['PUT', '/api/profiles/server/default'] as const

/** The keys of a save's body today: every key of the form but ModelsDir. */
const SAVED_KEYS = [
  'AttnRotDisable',
  'CudaAllreduce',
  'CudaDisableGraphs',
  'Hostname',
  'LogVerbosity',
  'ModelsMax',
  'ModelsMemoryMargin',
  'MoeCacheDirectIo',
  'OpencodeApiKey',
  'OpencodeBaseUrl',
  'Port',
  'RocblasUseHipblaslt',
  'RocmHostMemoryGtt',
  'RocprofAttach',
  'SaveStateOnShutdown',
  'StateDir',
  'Threads',
  'ThreadsBatch',
  'Webui',
  'WebuiMcpProxy',
]

beforeEach(() => {
  startAt('#/profiles/server/default')
})

afterEach(async () => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

async function loaded(options: BffOptions = {}) {
  const bff = fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  return { bff, main }
}

test('29 F3c.3: the server profile page has no Models folder box, label, About toggle or placeholder', async () => {
  const { main } = await loaded()
  expect(
    within(main).queryByRole('textbox', { name: 'Models folder' }),
    'no box named Models folder',
  ).toBeNull()
  expect(
    within(main).queryByRole('button', { name: 'About Models folder' }),
    'no About toggle for it',
  ).toBeNull()
  expect(main.textContent ?? '', 'no label or About text').not.toContain(
    'Models folder',
  )
  expect(
    main.querySelector('input[placeholder="/var/lib/llama.cpp/models"]'),
    'no placeholder of the folder the instance uses',
  ).toBeNull()
})

test('29 F3c.4: a save sends no ModelsDir key when the read has none', async () => {
  const { bff, main } = await loaded()
  fireEvent.change(
    within(main).getByRole('textbox', { name: 'Batch threads' }),
    { target: { value: '17' } },
  )
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(1))
  const values = bff.to(...PUT)[0]!.body as { values: Record<string, unknown> }
  expect(Object.keys(values.values).sort(), 'the keys a save sends').toEqual(
    SAVED_KEYS,
  )
  expect(values.values).not.toHaveProperty('ModelsDir')
})

test('29 F3c.6: the Snapshot folder keeps its label, and its two placeholders: the instance default when blank, the unused one when the document has no default', async () => {
  const blank = await loaded({
    serverProfile: () => reply(200, serverDoc({ StateDir: null })),
  })
  const box = within(blank.main).getByRole('textbox', {
    name: 'Snapshot folder',
  }) as HTMLInputElement
  expect(box.value).toBe('')
  expect(box.placeholder).toBe(
    en('server-folder-instance-default', '/var/lib/llama.cpp/state'),
  )
  cleanup()
  vi.unstubAllGlobals()

  const unused = await loaded({
    serverProfile: () =>
      reply(
        200,
        serverDoc(
          { StateDir: null },
          { defaults: { ...serverDoc().defaults, StateDir: null } },
        ),
      ),
  })
  const unusedBox = within(unused.main).getByRole('textbox', {
    name: 'Snapshot folder',
  }) as HTMLInputElement
  expect(unusedBox.placeholder).toBe(en('server-folder-unused-default'))
})
