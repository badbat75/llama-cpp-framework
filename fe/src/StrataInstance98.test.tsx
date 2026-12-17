// Brief 98 (S7wa, fe/briefs/98-strata-web-ui.md) criterion 98.9: the instance
// page of a Strata instance: the gateway note under the address card, and nothing
// hidden for Strata (the actions are the same as a llama.cpp instance's). The
// refusals strata-one-address and strata-bind-interface-absent are not written
// here: the Bind control's own labels are not in the strings this slice names
// (see the report).
import {
  cleanup,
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
  engine: 'strata',
  label: null,
}
const LLAMA: Instance = { ...INSTANCES[0]!, engine: 'llama.cpp' }

/** The instance page, once its run controls are drawn. */
async function instancePage(instance: Instance) {
  startAt(`#/instances/${instance.id}`)
  fakeBff({ engines: ENGINES_TWO, instances: [instance] })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: en('run-stop') })
  return main
}

test('98 98.9: a Strata instance page draws the gateway note under the address card, with a link to the gateway settings', async () => {
  const main = await instancePage(STRATA)
  const note = within(main).getByText(en('instance-strata-port-note'))
  const address = within(main).getByRole('heading', {
    name: en('instance-address-title'),
  })
  expect(
    address.compareDocumentPosition(note) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the note follows the address heading',
  ).toBeTruthy()
  expect(
    within(main)
      .getByRole('link', { name: en('instance-strata-gateway-link') })
      .getAttribute('href'),
    'the link goes to the gateway settings',
  ).toBe('#/settings/gateway')
})

test('98 98.9 and 98.11: a llama.cpp instance page draws no gateway note, while the Strata one does', async () => {
  const llama = await instancePage(LLAMA)
  expect(
    within(llama).queryByText(en('instance-strata-port-note')),
    'no note on a llama.cpp instance',
  ).toBeNull()
  cleanup()
  const strata = await instancePage(STRATA)
  within(strata).getByText(en('instance-strata-port-note'))
})

test('98 98.9 (guard): the Strata instance page draws the same buttons as a llama.cpp one, nothing hidden for Strata', async () => {
  // Both instances are the same fixture but for the engine, so the same routes answer.
  const names = (main: HTMLElement) =>
    within(main)
      .getAllByRole('button')
      .map((b) => b.textContent ?? '')
  // The boot control's own read answers after Stop is drawn: wait for it on both sides.
  const settled = async (main: HTMLElement) => {
    await waitFor(() =>
      expect(names(main).some((n) => n.includes('Start at boot'))).toBe(true),
    )
    return names(main)
  }
  const strata = await instancePage(STRATA)
  const strataNames = await settled(strata)
  cleanup()
  const llama = await instancePage(LLAMA)
  expect(strataNames, 'the same actions').toEqual(await settled(llama))
})
