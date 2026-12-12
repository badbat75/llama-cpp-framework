// fe/src/PageCopyPC1.test.tsx
// PC1 (PLAN.md): PageCopy sets its `mounted` ref in a passive effect, so a Copy
// pressed in the very commit that adds the button has its clipboard answer
// dropped and no status line shows. The press here comes from a
// MutationObserver callback, which runs right after the commit that added the
// button and before React flushes its passive effects.
import { createRoot } from 'react-dom/client'
import { afterEach, expect, test, vi } from 'vitest'
import PageCopy from './PageCopy.tsx'

const globals = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
const before = globals.IS_REACT_ACT_ENVIRONMENT

afterEach(() => {
  globals.IS_REACT_ACT_ENVIRONMENT = before
  Reflect.deleteProperty(navigator, 'clipboard')
  document.body.replaceChildren()
})

test('PC1: a Copy pressed in the commit that adds the button still says Copied.', async () => {
  // Outside act, so the commit and its effects are not flushed together.
  globals.IS_REACT_ACT_ENVIRONMENT = false
  const writeText = vi.fn().mockResolvedValue(undefined)
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
  const main = document.createElement('main')
  document.body.append(main)
  let pressedInCommit = false
  const observer = new MutationObserver(() => {
    const button = main.querySelector('button')
    if (button === null || pressedInCommit) return
    pressedInCommit = true
    button.click()
  })
  observer.observe(main, { childList: true, subtree: true })
  const root = createRoot(main)
  root.render(<PageCopy />)

  await vi.waitFor(() => expect(pressedInCommit).toBe(true), { timeout: 2000 })
  await vi.waitFor(() => expect(writeText).toHaveBeenCalledTimes(1), {
    timeout: 2000,
  })
  await vi.waitFor(
    () =>
      expect(main.querySelector('[role="status"]')?.textContent).toBe(
        'Copied.',
      ),
    { timeout: 2000 },
  )
  observer.disconnect()
  root.unmount()
})
