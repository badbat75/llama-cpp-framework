// Brief 102 (fe/briefs/102-strata-instances.md, section 7 "102 review"): the
// Strata instance's wording on the Instances list and the instance page, and
// its boot control (the five `-strata` keys, the coordinator's choice of the
// brief's recommendation), and the Strata port note under the address line.
// The Strata English is the brief's text, written here as literals: the keys
// are not in the EN mirror yet, so `en()` would throw before the red.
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
  reply,
  startAt,
  stubDialog,
  type Instance,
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

const STRATA: Instance = {
  ...INSTANCES[0]!,
  id: 'strata',
  engine: 'strata',
  label: null,
}
const LLAMA: Instance = { ...INSTANCES[0]!, engine: 'llama.cpp' }

// The brief's proposed English (102.9), the five `-strata` keys.
const BOOT_TOGGLE_STRATA = 'start Strata when the system starts'
const BOOT_HINT_STRATA =
  "Starts Strata when the system starts, before anyone logs in: the instance's service is enabled."
const BOOT_ON_STRATA = 'Strata will start when the system starts.'
const BOOT_OFF_STRATA = 'Strata will no longer start when the system starts.'
const BOOT_LOAD_FAILED_STRATA =
  'Whether Strata starts at boot could not be read.'

/** The instance page, once its run controls are drawn. */
async function instancePage(
  instance: Instance,
  options: Parameters<typeof fakeBff>[0] = {},
) {
  startAt(`#/instances/${instance.id}`)
  fakeBff({ engines: ENGINES_TWO, instances: [instance], ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: en('run-stop') })
  return main
}

/** The Start at boot group of the page, once its read has answered. */
async function bootGroup(main: HTMLElement): Promise<HTMLElement> {
  return within(main).findByRole('group', { name: en('boot-label') })
}

// ── 102.9: failure paths first ──────────────────────────────────────────

test('102 102.9: a Strata instance whose boot read fails shows the Strata load-failed text, not the llama-server one', async () => {
  const main = await instancePage(STRATA, {
    boot: { read: () => reply(500, { error: 'secret-detail' }) },
  })
  const group = await bootGroup(main)
  const message = await within(group).findByText(BOOT_LOAD_FAILED_STRATA)
  expect(message.tagName, 'a paragraph').toBe('P')
  expect(
    within(group).queryByText(en('boot-load-failed')),
    'no llama-server text',
  ).toBeNull()
})

test('102 102.9: a Strata instance shows its toggle and hint with the Strata texts, and no unit name', async () => {
  const main = await instancePage(STRATA)
  const group = await bootGroup(main)
  within(group).getByRole('checkbox', { name: BOOT_TOGGLE_STRATA })
  expect(
    within(group).queryByRole('checkbox', { name: en('boot-toggle') }),
    'not the llama-server toggle',
  ).toBeNull()
  within(group).getByText(BOOT_HINT_STRATA)
  expect(
    within(group).queryByText(en('boot-hint')),
    'not the llama-server hint',
  ).toBeNull()
  expect(group.textContent, 'the hint names no systemd unit').not.toMatch(
    /systemctl|llama\.cpp@|llama-server/,
  )
})

test('102 102.9: a Strata instance answers a change with the Strata on and off texts', async () => {
  const main = await instancePage(STRATA)
  const group = await bootGroup(main)
  const box = within(group).getByRole('checkbox', {
    name: BOOT_TOGGLE_STRATA,
  }) as HTMLInputElement
  expect(box.checked).toBe(false)
  fireEvent.click(box)
  await within(group).findByText(BOOT_ON_STRATA)
  fireEvent.click(box)
  await within(group).findByText(BOOT_OFF_STRATA)
  expect(
    within(group).queryByText(en('boot-on')),
    'no llama-server on text',
  ).toBeNull()
})

test('102 102.9 (guard): a llama.cpp instance keeps the current boot keys and draws no Strata text', async () => {
  const main = await instancePage(LLAMA)
  const group = await bootGroup(main)
  within(group).getByRole('checkbox', { name: en('boot-toggle') })
  within(group).getByText(en('boot-hint'))
  expect(
    within(group).queryByText(BOOT_TOGGLE_STRATA),
    'no Strata toggle on llama.cpp',
  ).toBeNull()
  expect(
    within(group).queryByText(BOOT_HINT_STRATA),
    'no Strata hint on llama.cpp',
  ).toBeNull()
})

// ── 102.8: the engine line names the engine, not its id ─────────────────

test('102 102.8: the Instances list reads "Strata instance" for a strata row and "llama.cpp instance" for a llama.cpp row', async () => {
  startAt('#/')
  fakeBff({ engines: ENGINES_TWO, instances: [LLAMA, STRATA] })
  render(<App />)
  const list = await within(screen.getByRole('main')).findByRole('list')
  const items = within(list).getAllByRole('listitem')
  expect(items).toHaveLength(2)
  const engineLine = (item: HTMLElement) =>
    item.querySelector('.tile-engine')?.textContent ?? ''
  expect(engineLine(items[0]!), 'llama.cpp row').toBe('llama.cpp instance')
  expect(engineLine(items[1]!), 'strata row').toBe('Strata instance')
})

test('102 102.8: the instance page reads "Strata instance" under the heading of a strata row', async () => {
  const main = await instancePage(STRATA)
  const line = main.querySelector('.instance-header .engine')
  expect(line?.textContent).toBe('Strata instance')
})

// ── 102.10: the port note sits under the address line ───────────────────

test('102 102.10: on a Strata instance the port note comes right after the address line, before the run row and the boot control', async () => {
  const main = await instancePage(STRATA)
  const note = within(main).getByText(en('instance-strata-port-note'))
  const runStop = within(main).getByRole('button', { name: en('run-stop') })
  const group = await bootGroup(main)
  const follows = (a: Node, b: Node) =>
    (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
  expect(follows(note, runStop), 'the note is before the run row').toBe(true)
  expect(follows(note, group), 'the note is before the boot control').toBe(true)
  // The note is in the header, with the address line.
  expect(
    note.closest('.instance-header'),
    'the note sits in the header',
  ).not.toBeNull()
})

test('102 102.10 (guard): the Strata port note keeps its text and its link to the gateway settings', async () => {
  const main = await instancePage(STRATA)
  const note = within(main).getByText(en('instance-strata-port-note'))
  const link = within(note.parentElement!).getByRole('link', {
    name: en('instance-strata-gateway-link'),
  })
  expect(link.getAttribute('href')).toBe('#/settings/gateway')
  await waitFor(() => expect(note.className).toBe('muted'))
})
