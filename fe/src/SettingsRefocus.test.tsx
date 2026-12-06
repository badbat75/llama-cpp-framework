// fe/src/SettingsRefocus.test.tsx
// Settings.tsx, SettingsPage: Read again sets the `refocus` flag, and the
// `[read]` effect moves the focus once the read that answers the click lands.
// The race: an effect of an EARLIER commit still pending when the click lands
// runs inside the click's render, after the flag is set, takes the flag and
// clears it, so the answer to the click finds no flag and the focus never
// moves. This pins the focus on the Network page (the shared SettingsPage).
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
  held,
  navigate,
  reply,
  SETTINGS,
  settled,
  startAt,
} from './test/bff.ts'

const HASH = '#/settings/network'
const GET = '/api/settings'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

test('Settings refocus: Read again clicked before the failure effect flushed still moves the focus to the h1 when the new read lands', async () => {
  let n = 0
  const second = held()
  const bff = fakeBff({
    settings: (init) => {
      n += 1
      if (n === 1) return reply(503, { key: 'client-unavailable', args: [] })
      return second.answer(init)
    },
  })
  const view = render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })

  // A MutationObserver is a microtask after the failure's commit, and React
  // runs that commit's passive effects in a later task: the click lands while
  // the `[read]` effect of the failure is still pending (the NS3.11 pins
  // flush it first, which is why they never see this).
  let clicks = 0
  const observer = new MutationObserver(() => {
    if (clicks > 0) return
    const again = Array.from(document.querySelectorAll('button')).find(
      (b) => b.textContent === en('read-again'),
    )
    if (again === undefined) return
    clicks += 1
    // A mouse press focuses the button before the click; the failure's effect
    // sees the button, not the body, as the focus when it runs.
    again.focus()
    fireEvent.click(again)
  })
  observer.observe(document.body, { childList: true, subtree: true })
  navigate(HASH)
  const main = screen.getByRole('main')
  const rerender = () => view.rerender(<App />)
  await waitFor(() => expect(clicks, 'the click landed').toBe(1))
  observer.disconnect()
  await within(main).findByText(en('settings-loading'))
  expect(bff.to('GET', GET), 'one new GET').toHaveLength(2)
  const h1 = within(main).getByRole('heading', { level: 1 })

  second.resolve(reply(200, SETTINGS))
  await within(main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  await settled(rerender, () =>
    expect(document.activeElement, 'the focus is on the h1').toBe(h1),
  )
})
