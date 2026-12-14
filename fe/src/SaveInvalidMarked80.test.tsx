// fe/src/SaveInvalidMarked80.test.tsx
// Brief 80 (fe/briefs/80-polish-leftovers.md), criterion 80.3 on the two
// pages the shared save fixtures cover: the Server profile form and the
// model profile page. The `save-invalid` line shows only while a field
// carries a mark: after a refused save, editing until no field is marked
// clears the line while the form is still dirty; a save that succeeds leaves
// no line; Discard clears the marks and the line. The fixtures are
// test/savealert.tsx's; the refused saves are the ones 1b.31 and 198h pin
// (Port 'abc', Top-K 'abc'), repeated here because a test file imports no
// other test file.
import { cleanup, fireEvent, waitFor, within } from '@testing-library/react'
import { afterEach, expect, test } from 'vitest'
import { en, startAt } from './test/bff.ts'
import {
  AS_LOADED,
  PORT,
  PORT_LOADED,
  PROFILE_PUT,
  SERVER_PUT,
  TOP_K,
  box,
  expectClean,
  expectDirty,
  expectError,
  expectNoAlert,
  expectNoError,
  profileLoaded,
  profileStatus,
  saveButton,
  sent,
  serverLoaded,
  serverStatus,
  typeInput,
} from './test/savealert.tsx'

const INVALID = en('save-invalid')
const DISCARD = en('save-discard')
const SAVED = en('save-saved')

afterEach(() => {
  cleanup()
  startAt('')
})

/** The Server page with a refused save: Port 'abc' fails the whole-number
 * check, the bar says save-invalid, the field is marked, nothing is sent. */
async function serverRefused() {
  const page = await serverLoaded()
  typeInput(box(page.main, PORT), 'abc')
  fireEvent.click(saveButton(page.main))
  await within(page.main).findByText(INVALID)
  expect(
    page.bff.to('PUT', SERVER_PUT),
    'the refused save sends nothing',
  ).toHaveLength(0)
  return page
}

/** The model profile page with a refused save: Top-K 'abc' fails the
 * whole-number check, the bar says save-invalid, the field is marked,
 * nothing is sent. */
async function profileRefused() {
  const page = await profileLoaded()
  typeInput(box(page.main, TOP_K), 'abc')
  fireEvent.click(saveButton(page.main))
  await within(page.main).findByText(INVALID)
  expect(
    page.bff.to('PUT', PROFILE_PUT),
    'the refused save sends nothing',
  ).toHaveLength(0)
  return page
}

// ── The Server page ───────────────────────────────────────────────────────

test('80.3, the Server page: after a refused save, editing until no field is marked clears the line while the form is still dirty', async () => {
  const { main } = await serverRefused()
  const status = serverStatus(main)
  expectError(
    box(main, PORT),
    en('field-error-number', '1', '32'),
    'the refused save marks Port',
  )
  // The edit to a valid number different from the loaded one: the mark
  // clears, the form stays dirty, so only the marked-fields rule can clear
  // the line.
  typeInput(box(main, PORT), '9')
  expectNoError(box(main, PORT), 'the edit cleared the mark')
  expectDirty(main, status, 'the form is still dirty')
  expectNoAlert(status, 'the line lives only while a field is marked')
})

test('80.3, the Server page: after marks are set, a save that succeeds leaves no line', async () => {
  const { bff, main } = await serverRefused()
  typeInput(box(main, PORT), '9')
  await sent(main, bff, SERVER_PUT)
  await waitFor(() => expect(serverStatus(main).textContent).toBe(SAVED))
  expect(
    within(main).queryByText(INVALID),
    'no line after the successful save',
  ).toBeNull()
})

test('80.3, the Server page: Discard clears the marks and the line', async () => {
  const { main } = await serverRefused()
  const status = serverStatus(main)
  fireEvent.click(within(main).getByRole('button', { name: DISCARD }))
  expect(box(main, PORT).value, 'Port back to loaded').toBe(PORT_LOADED)
  expectNoError(box(main, PORT), 'no mark after Discard')
  expectClean(main, status, 'the form is clean')
  expectNoAlert(status, 'the line is gone')
})

// ── The model profile page ────────────────────────────────────────────────

test('80.3, the model profile page: after a refused save, editing until no field is marked clears the line while the form is still dirty', async () => {
  const { main } = await profileRefused()
  const status = profileStatus(main)
  expectError(
    box(main, TOP_K),
    en('field-error-whole-number'),
    'the refused save marks Top-K',
  )
  // The edit to a whole number different from the loaded one: the mark
  // clears, the form stays dirty.
  typeInput(box(main, TOP_K), '7')
  expectNoError(box(main, TOP_K), 'the edit cleared the mark')
  expectDirty(main, status, 'the form is still dirty')
  expectNoAlert(status, 'the line lives only while a field is marked')
})

test('80.3, the model profile page: after marks are set, a save that succeeds leaves no line', async () => {
  const { bff, main } = await profileRefused()
  typeInput(box(main, TOP_K), '7')
  await sent(main, bff, PROFILE_PUT)
  await waitFor(() => expect(profileStatus(main).textContent).toBe(SAVED))
  expect(
    within(main).queryByText(INVALID),
    'no line after the successful save',
  ).toBeNull()
})

test('80.3, the model profile page: Discard clears the marks and the line', async () => {
  const { main } = await profileRefused()
  const status = profileStatus(main)
  fireEvent.click(within(main).getByRole('button', { name: DISCARD }))
  expect(box(main, TOP_K).value, 'Top-K back to loaded').toBe(
    AS_LOADED['top-k'],
  )
  expectNoError(box(main, TOP_K), 'no mark after Discard')
  expectClean(main, status, 'the form is clean')
  expectNoAlert(status, 'the line is gone')
})
