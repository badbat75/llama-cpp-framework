// Brief 87, slice 87d (fe/briefs/87-instance-profile-polish.md, 87.27): the
// "Copy settings from another entry" panel of the instance profile's model
// entry page carries the class `entry-copy-panel` besides `confirm-group`. The
// class sits on the panel alone. Absence first: the panel is not drawn while
// it is closed, and the open panel is the positive control in the same test.
//
// The look is CSS (fe/src/Reflow87d.test.ts); jsdom applies no sheet, so this
// file pins the markup only.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import { instanceProfileModelHref } from './route.ts'
import {
  MODEL_PROFILE_ID,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'office'
const SERVER = 'office-server'
const MODEL = MODEL_PROFILE_ID
const FIRST = 'Gemma-3-12B'
const OTHER = 'Qwen3-14B'
const UNNAMED = 'Llama-3-8B'
const ALL = [MODEL, FIRST, OTHER, UNNAMED]

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: ALL, usedBy: ['default'] },
]
const SERVERS: ServerProfile[] = [{ id: SERVER, tags: [], port: 8081 }]

function modelRow(id: string, name: string | null): ModelProfile {
  return {
    id,
    name,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: `/m/${id}.gguf`,
  }
}

const MODEL_POOL: ModelProfile[] = [
  modelRow(MODEL, MODEL),
  modelRow(FIRST, 'Gemma 12B'),
  modelRow(OTHER, 'Qwen 14B'),
  modelRow(UNNAMED, null),
]

beforeEach(() => {
  localStorage.clear()
})

afterEach(() => {
  cleanup()
  localStorage.clear()
  startAt('')
})

/** The entry page with its reads in and the bff quiet; returns its main. */
async function page(): Promise<HTMLElement> {
  startAt(instanceProfileModelHref(PROFILE, MODEL))
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: ALL.map((id) => ({ id, keys: 10 })),
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          { device: 'CUDA0,ROCm0', 'ctx-size': '8192' },
          { profile: PROFILE, server: SERVER, revision: 'r-own' },
        ),
      ),
    modelProfile: () => reply(200, modelProfileDoc({}, { usedBy: [PROFILE] })),
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(bff)
  return main
}

/** The copy button, by its brief text. */
function copyButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', {
    name: en('instance-profile-entry-copy-open'),
  })
}

/** Opens the panel by its button and waits until the button reports it open. */
async function openPanel(main: HTMLElement): Promise<HTMLElement> {
  const button = copyButton(main)
  fireEvent.click(button)
  await waitFor(() => expect(button.getAttribute('aria-expanded')).toBe('true'))
  const id = button.getAttribute('aria-controls')
  const panel = id ? document.getElementById(id) : null
  expect(panel, 'the panel the copy button controls').not.toBeNull()
  return panel!
}

test('87.27: no element carries entry-copy-panel while the panel is closed, and the open panel is the one that does', async () => {
  const main = await page()
  expect(
    document.querySelectorAll('.entry-copy-panel').length,
    'no copy panel is drawn while the panel is closed',
  ).toBe(0)
  await openPanel(main)
  expect(
    document.querySelectorAll('.entry-copy-panel').length,
    'the open panel carries the class, and it is the only element that does',
  ).toBe(1)
})

test('87.27: the open panel carries entry-copy-panel besides confirm-group, and neither its button nor its select carries the class', async () => {
  const main = await page()
  const button = copyButton(main)
  const panel = await openPanel(main)
  expect(
    panel.classList.contains('entry-copy-panel'),
    'the panel carries entry-copy-panel (87.27)',
  ).toBe(true)
  expect(
    panel.classList.contains('confirm-group'),
    'the panel keeps confirm-group (87.27)',
  ).toBe(true)
  expect(
    button.classList.contains('entry-copy-panel'),
    'the button does not carry the panel class',
  ).toBe(false)
  const select = within(panel).getByRole('combobox', {
    name: en('instance-profile-entry-copy-from'),
  })
  expect(
    select.classList.contains('entry-copy-panel'),
    'the select does not carry the panel class: its width is a rule of its own (87.28)',
  ).toBe(false)
})
