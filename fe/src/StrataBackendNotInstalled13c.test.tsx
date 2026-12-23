// PLAN.md 13c: a Strata server profile whose file names a build that is not
// installed (`Backend = cuda`, only `hip` there). The select shows the stored
// value as its own option, marked as not installed, last (as a device select
// keeps the file's device, brief 19 G.16), and the installed build can be
// picked and saved.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { en, fakeBff, reply, startAt, stubDialog } from './test/bff.ts'

const PUT = '/api/profiles/server/default'
/** The words of the new key `strata-backend-not-installed`. */
const MISSING = () => `${en('strata-backend-cuda')} (not installed)`

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/profiles/server/default')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

async function open() {
  const bff = fakeBff({
    profileNames: {
      server: { default: 'default' },
      instance: { default: 'Main profile' },
      model: {},
    },
    serverProfile: () =>
      reply(200, {
        id: 'default',
        name: 'default',
        engine: 'strata',
        engineAvailable: true,
        values: { Backend: 'cuda' },
        defaults: {
          ShutdownTimeout: '30',
          AnswerRoom: 'on',
          ReasoningCloseRetry: 'off',
        },
        backends: ['hip'],
        tags: [],
        revision: 'r-strata-1',
        usedBy: ['default'],
        instance: 'default',
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  const select = () =>
    within(main).getByRole('combobox', {
      name: en('strata-server-backend'),
    }) as HTMLSelectElement
  await within(main).findByRole(
    'combobox',
    { name: en('strata-server-backend') },
    { timeout: 1500 },
  )
  return { bff, main, select }
}

test('13c BS.1: a stored build that is not installed is the selected option, marked, after the installed one', async () => {
  const { select } = await open()
  expect([...select().options].map((o) => o.textContent)).toEqual([
    en('strata-backend-hip'),
    MISSING(),
  ])
  expect(select().selectedOptions[0]?.textContent).toBe(MISSING())
})

test('13c BS.2: picking the installed build keeps the select and saves it', async () => {
  const { bff, main, select } = await open()
  const hip = [...select().options].find(
    (o) => o.textContent === en('strata-backend-hip'),
  )!
  fireEvent.change(select(), { target: { value: hip.value } })
  expect(select().selectedOptions[0]?.textContent).toBe(
    en('strata-backend-hip'),
  )
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await within(main).findByText(en('save-saved'))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({
    revision: 'r-strata-1',
    values: { Backend: 'hip' },
  })
})
