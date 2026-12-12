// M6Af: the probe read's role="status" must already be in the DOM, empty, when
// the loading text arrives: some screen readers do not announce text present
// when a live region mounts (MDN, ARIA live regions: have the region in the
// markup before its content changes). So the Usage section holds the region
// BEFORE the devices request is sent, the same element carries the loading
// text while the read is held, and a later read reuses that element.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  GPUS,
  METRICS,
  NODE,
  deferred,
  en,
  fakeBff,
  held,
  reply,
  startAt,
} from './test/bff.ts'

beforeEach(() => startAt('#/node'))
afterEach(() => {
  cleanup()
  startAt('')
})

const PCI = ['0000:03:00.0', '0000:07:00.0', '0000:80:00.0']
const HOST = {
  ...NODE,
  gpus: PCI.map((pci, i) => ({ ...GPUS[0]!, pci, name: `Card ${i}` })),
}
const NO_READING = PCI.map((pci) => ({ pci, reason: 'memory-no-source' }))
const PROBE = {
  probedAt: '2026-11-20T09:14:03Z',
  devices: [
    {
      id: 'ROCm0',
      name: 'Card 0',
      backend: 'ROCm',
      totalMib: 32624,
      freeMib: 32420,
    },
  ],
}

/** The probe's live region: the Usage section's `p` with role="status" (the stale line is a div). */
const region = (): HTMLElement | null => {
  const h2 = [...document.querySelectorAll('main h2')].find(
    (h) => h.textContent === en('node-usage-title'),
  )
  return (
    h2?.closest('section')?.querySelector<HTMLElement>('p[role="status"]') ??
    null
  )
}
const LOADING = en('node-usage-probe-loading')
const BOUND = { timeout: 3000 }

const open = async (devices: () => Promise<Response> | Response) => {
  fakeBff({
    node: HOST,
    metrics: { ...METRICS, gpus: NO_READING },
    devices,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
}

test('M6Af: the status region is in the Usage section, empty, when the devices request is sent', async () => {
  const gate = deferred()
  let atCall: { el: HTMLElement | null; text: string | null } | null = null
  await open(() => {
    const el = region()
    atCall ??= { el, text: el === null ? null : (el.textContent ?? '') }
    return gate.promise
  })
  await waitFor(() => expect(atCall).not.toBeNull(), BOUND)
  expect(atCall!.el, 'a status region existed before the read').not.toBeNull()
  expect(atCall!.text, 'and it was empty').toBe('')
  expect(
    atCall!.el!.hasAttribute('hidden'),
    'and it was not hidden (out of the accessibility tree)',
  ).toBe(false)
  await act(async () => gate.resolve(reply(200, PROBE)))
})

test('M6Af: the region is exposed and empty in a commit before the loading text lands', async () => {
  const h = held()
  const gate = deferred()
  fakeBff({
    node: h.answer,
    metrics: { ...METRICS, gpus: NO_READING },
    devices: () => gate.promise,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  // The skeleton shows: the page's own loading status carries text, and the
  // probe's region is beside it, empty, and exposed (no hidden attribute).
  await screen.findByText(en('node-loading'), undefined, BOUND)
  const exposed = screen
    .getAllByRole('status')
    .filter((e) => (e.textContent ?? '') === '')
  expect(exposed, 'one exposed empty status in the skeleton').toHaveLength(1)
  const el = exposed[0]!
  expect(el.hasAttribute('hidden')).toBe(false)
  expect(el).toBe(region())
  await act(async () => h.resolve(reply(200, HOST)))
  await waitFor(() => expect(region()?.textContent).toBe(LOADING), BOUND)
  expect(region(), 'the same element now carries the text').toBe(el)
  await act(async () => gate.resolve(reply(200, PROBE)))
  await waitFor(
    () => expect(region()?.textContent ?? '').not.toBe(LOADING),
    BOUND,
  )
})

test('M6Af: the same element carries the loading text while the read is held and none after it ends', async () => {
  const gate = deferred()
  let before: HTMLElement | null = null
  let called = false
  await open(() => {
    before ??= region()
    called = true
    return gate.promise
  })
  await waitFor(() => expect(called).toBe(true), BOUND)
  await waitFor(() => expect(region()?.textContent).toBe(LOADING), BOUND)
  expect(region(), 'the element that was there before the read').toBe(before)
  await act(async () => gate.resolve(reply(200, PROBE)))
  await screen.findByText('ROCm0: Card 0', undefined, BOUND)
  await waitFor(
    () => expect(region()?.textContent ?? '').not.toBe(LOADING),
    BOUND,
  )
})

test('M6Af: a second read reuses the region element and shows the loading text again', async () => {
  const gate = deferred()
  let n = 0
  await open(() => {
    n += 1
    return n === 1 ? reply(500, {}) : gate.promise
  })
  await screen.findByText(en('node-failed'), undefined, BOUND)
  const first = region()
  expect(first, 'the region stays when the probe read failed').not.toBeNull()
  expect(first!.textContent ?? '').not.toBe(LOADING)

  fireEvent.click(screen.getAllByRole('button', { name: en('read-again') })[0]!)
  await waitFor(() => expect(region()?.textContent).toBe(LOADING), BOUND)
  expect(region(), 'the same element, not a new one').toBe(first)
  await act(async () => gate.resolve(reply(200, PROBE)))
  await waitFor(
    () => expect(region()?.textContent ?? '').not.toBe(LOADING),
    BOUND,
  )
})
