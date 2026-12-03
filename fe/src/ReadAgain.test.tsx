// ReadAgain (fe/briefs/24-ux-audit.md, 23 A9.2): a rejected read is handled
// by the button, and a press while the read runs reads once.
import {
  act,
  cleanup,
  fireEvent,
  render,
  waitFor,
} from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { ReadAgain } from './ReadAgain.tsx'
import { en } from './test/bff.ts'

afterEach(() => cleanup())

function button(): HTMLElement {
  return document.querySelector('button') as HTMLElement
}

test('LO4.2: a rejected read leaves no unhandled rejection, and the button reads again', async () => {
  const seen: unknown[] = []
  const onUnhandled = (reason: unknown) => seen.push(reason)
  process.on('unhandledRejection', onUnhandled)
  try {
    const onRead = vi.fn(() => Promise.reject(new Error('read failed')))
    render(<ReadAgain onRead={onRead} />)
    fireEvent.click(button())
    await waitFor(() => {
      fireEvent.click(button())
      expect(onRead, 'a second press reads again').toHaveBeenCalledTimes(2)
    })
    await act(async () => {
      await new Promise((done) => setTimeout(done, 0))
    })
    expect(seen, 'no unhandled rejection').toEqual([])
  } finally {
    process.off('unhandledRejection', onUnhandled)
  }
})

test('LO4.2: a press while the read runs reads once', async () => {
  let release: () => void = () => {}
  const onRead = vi.fn(
    () =>
      new Promise<void>((done) => {
        release = done
      }),
  )
  render(<ReadAgain onRead={onRead} />)
  fireEvent.click(button())
  fireEvent.click(button())
  expect(onRead, 'the second press is ignored').toHaveBeenCalledTimes(1)
  expect(button().textContent).toBe(en('read-again'))
  await act(async () => release())
  await waitFor(() => {
    fireEvent.click(button())
    expect(onRead, 'after the read, a press reads again').toHaveBeenCalledTimes(
      2,
    )
  })
})
