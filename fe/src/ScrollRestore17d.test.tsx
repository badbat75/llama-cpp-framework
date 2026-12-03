// Scroll kept on Back and Forward (fe/briefs/17-ux-pass.md, section U17d,
// criteria 17 U17d.1 to 17 U17d.8). The whole app renders against a fake bff.
//
// jsdom has no layout, no Navigation API, no ResizeObserver and no scroll
// restoration, so the fakes are here: `window.navigation` keeps one key per
// history entry (a hashchange listener, registered before the app's own,
// makes the entry a navigation opens and a traversal leaves alone); `scrollY`
// and `scrollTo` are a number the test sets and a spy; the page's height is
// `document.documentElement.scrollHeight`, a number the test sets; and the
// ResizeObserver of the restoring is a fake the test fires by hand.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import {
  afterEach,
  beforeEach,
  expect,
  test,
  vi,
  type MockInstance,
} from 'vitest'
import App from './App.tsx'
import {
  arrived,
  en,
  fakeBff,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

// ── the fakes ────────────────────────────────────────────────────────────

type Entry = { key: string }

let entries: Entry[] = []
let index = 0
let made = 0
let traversing = false
let scrollY = 0
let pageHeight = 2000
let scrollToSpy: MockInstance
let focusSpy: MockInstance
let dialogs: ReturnType<typeof stubDialog>

/** A new history entry: a navigation the browser makes. A traversal is not. */
function recordEntry() {
  if (traversing) return
  made += 1
  entries = [...entries.slice(0, index + 1), { key: `entry-${made}` }]
  index = entries.length - 1
}

/** A ResizeObserver the test fires: `grow` answers every live one. */
class FakeResizeObserver {
  static live: FakeResizeObserver[] = []
  readonly targets: Element[] = []
  readonly callback: ResizeObserverCallback
  constructor(callback: ResizeObserverCallback) {
    this.callback = callback
  }
  observe(target: Element) {
    this.targets.push(target)
    FakeResizeObserver.live.push(this)
  }
  unobserve() {}
  disconnect() {
    FakeResizeObserver.live = FakeResizeObserver.live.filter((o) => o !== this)
  }
}

/** The page becomes `height` tall, and every live observer is told. */
function grow(height: number) {
  pageHeight = height
  for (const ro of [...FakeResizeObserver.live]) {
    ro.callback([], ro as unknown as ResizeObserver)
  }
}

beforeEach(() => {
  entries = [{ key: 'entry-0' }]
  index = 0
  made = 0
  traversing = false
  scrollY = 0
  pageHeight = 2000
  FakeResizeObserver.live = []
  window.addEventListener('hashchange', recordEntry)
  Object.defineProperty(window, 'navigation', {
    configurable: true,
    get: () => ({
      get currentEntry() {
        return { key: entries[index]!.key }
      },
    }),
  })
  Object.defineProperty(window, 'scrollY', {
    configurable: true,
    get: () => scrollY,
  })
  Object.defineProperty(document.documentElement, 'scrollHeight', {
    configurable: true,
    get: () => pageHeight,
  })
  Object.defineProperty(history, 'scrollRestoration', {
    configurable: true,
    writable: true,
    value: 'auto',
  })
  scrollToSpy = vi.spyOn(window, 'scrollTo').mockImplementation(((
    ...args: unknown[]
  ) => {
    scrollY = Math.min(
      Number(args[1]),
      Math.max(0, pageHeight - window.innerHeight),
    )
  }) as never)
  focusSpy = vi.spyOn(HTMLElement.prototype, 'focus')
  dialogs = stubDialog()
  startAt('#/')
})

afterEach(async () => {
  await flushTasks()
  cleanup()
  window.removeEventListener('hashchange', recordEntry)
  Reflect.deleteProperty(window, 'navigation')
  Reflect.deleteProperty(window, 'scrollY')
  Reflect.deleteProperty(document.documentElement, 'scrollHeight')
  Reflect.deleteProperty(history, 'scrollRestoration')
  scrollToSpy.mockRestore()
  focusSpy.mockRestore()
  dialogs.restore()
  vi.unstubAllGlobals()
  vi.useRealTimers()
  startAt('')
})

// ── helpers ──────────────────────────────────────────────────────────────

/** Lets jsdom's queued tasks (a hashchange, a history traversal) run. */
async function flushTasks(n = 2) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

/** A link or a typed address: a new history entry. */
async function visit(hash: string) {
  await act(async () => {
    window.location.hash = hash
    await new Promise((r) => setTimeout(r, 0))
  })
}

/** The browser's Back button: the entry moves, then jsdom traverses. */
async function pressBack() {
  await act(async () => {
    traversing = true
    index = Math.max(0, index - 1)
    window.history.back()
    await new Promise((r) => setTimeout(r, 0))
    await new Promise((r) => setTimeout(r, 0))
    traversing = false
  })
}

/** The browser's Forward button. */
async function pressForward() {
  await act(async () => {
    traversing = true
    index = Math.min(entries.length - 1, index + 1)
    window.history.forward()
    await new Promise((r) => setTimeout(r, 0))
    await new Promise((r) => setTimeout(r, 0))
    traversing = false
  })
}

/** Renders the app at the Overview and waits for it. */
async function startOverview(options: BffOptions = {}) {
  fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: en('overview-title'),
  })
  // The first render does not move the focus (no page change yet): only the title.
  await waitFor(() =>
    expect(document.title).toBe(en('page-title', en('overview-title'))),
  )
  return { main, h1 }
}

/** The instance page of `default` (its label is its id in the fixtures). */
async function instanceH1(main: HTMLElement): Promise<HTMLElement> {
  return within(main).findByRole('heading', { level: 1, name: 'default' })
}

async function overviewH1(main: HTMLElement): Promise<HTMLElement> {
  return within(main).findByRole('heading', {
    level: 1,
    name: en('overview-title'),
  })
}

/** Calls of scrollTo(0, y) so far. */
function scrolledTo(y: number): number {
  return scrollToSpy.mock.calls.filter((c) => c[1] === y).length
}

/** Whether `el` took the focus with the scroll kept (`preventScroll`). */
function focusedKeepingScroll(el: HTMLElement): boolean {
  return focusSpy.mock.calls.some(
    (args, i) =>
      focusSpy.mock.contexts[i] === el &&
      (args[0] as FocusOptions | undefined)?.preventScroll === true,
  )
}

/** Whether `el` was focused by a plain focus() call, as a new entry does. */
function focusedPlain(el: HTMLElement): boolean {
  return focusSpy.mock.calls.some(
    (args, i) =>
      focusSpy.mock.contexts[i] === el &&
      !(args[0] as FocusOptions | undefined)?.preventScroll,
  )
}

/** The Server form's Batch threads box, edited: a dirty page. */
function editBatchThreads(main: HTMLElement) {
  const box = within(main).getByRole('textbox', {
    name: 'Batch threads',
  }) as HTMLInputElement
  fireEvent.change(box, { target: { value: '17' } })
}

/**
 * Overview at 600, the instance page at 200, and Back: the Overview is shown
 * again, restored. The starting point of the restoring tests.
 */
async function backToRestoredOverview(main: HTMLElement) {
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  await pressBack()
  const h1 = await overviewH1(main)
  await arrived(h1, en('page-title', en('overview-title')))
  return h1
}

// ── U17d.1 to U17d.8 ─────────────────────────────────────────────────────

test('17 U17d.1: Back to the Overview scrolls it to where it was left (0, 600), with its h1 focused without scrolling', async () => {
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  await pressBack()
  const h1 = await overviewH1(main)
  await arrived(h1, en('page-title', en('overview-title')))
  expect(scrolledTo(600), 'scrollTo(0, 600) was called').toBeGreaterThan(0)
  expect(
    focusedKeepingScroll(h1),
    'focus({ preventScroll: true }) on the h1',
  ).toBe(true)
})

test('17 U17d.2: Forward to the instance page scrolls it to its own position (0, 200), the same way', async () => {
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  await pressBack()
  await arrived(await overviewH1(main), en('page-title', en('overview-title')))
  await pressForward()
  const h1 = await instanceH1(main)
  await arrived(h1, en('page-title', 'default'))
  expect(scrolledTo(200), 'scrollTo(0, 200) was called').toBeGreaterThan(0)
  expect(focusedKeepingScroll(h1), 'focus({ preventScroll: true })').toBe(true)
})

test('17 U17d.3: a link to an address visited before, as a new entry, restores nothing and focuses its h1 with no preventScroll', async () => {
  const { main } = await startOverview()
  await backToRestoredOverview(main)
  await visit('#/instances/default')
  const h1 = await instanceH1(main)
  await arrived(h1, en('page-title', 'default'))
  expect(scrolledTo(200), 'no position is restored').toBe(0)
  expect(focusedPlain(h1), 'focus() with no options').toBe(true)
  expect(focusedKeepingScroll(h1)).toBe(false)
})

test('17 U17d.4 (rule): the restoring gives up after 5 s', async () => {
  vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  pageHeight = 500
  await pressBack()
  await flushTasks()
  expect(scrolledTo(600)).toBe(1)
  vi.advanceTimersByTime(5_000)
  grow(1000)
  expect(scrolledTo(600), 'no call after the 5 s bound').toBe(1)
})

test('17 U17d.5: a wheel before the restoring ends it: no later scrollTo', async () => {
  vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  pageHeight = 500
  await pressBack()
  await arrived(await overviewH1(main), en('page-title', en('overview-title')))
  expect(scrolledTo(600)).toBe(1)
  fireEvent.wheel(document.body)
  grow(1000)
  expect(scrolledTo(600), 'the wheel ended the restoring').toBe(1)
})

test('17 U17d.5: a keydown before the restoring ends it: no later scrollTo', async () => {
  vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  pageHeight = 500
  await pressBack()
  await arrived(await overviewH1(main), en('page-title', en('overview-title')))
  expect(scrolledTo(600)).toBe(1)
  fireEvent.keyDown(document.body, { key: 'ArrowDown' })
  grow(1000)
  expect(scrolledTo(600), 'the keydown ended the restoring').toBe(1)
})

test('17 U17d.5: a navigation before the restoring ends it: the next page is not scrolled to the old position', async () => {
  vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  pageHeight = 500
  await pressBack()
  await arrived(await overviewH1(main), en('page-title', en('overview-title')))
  expect(scrolledTo(600)).toBe(1)
  await visit('#/instances/coder')
  await within(main).findByRole('heading', { level: 1, name: 'coder' })
  grow(1000)
  expect(scrolledTo(600), 'the navigation ended the restoring').toBe(1)
})

test('17 U17d.6: Back with unsaved edits opens the dialog, and Keep editing scrolls nothing', async () => {
  const { main } = await startOverview()
  await visit('#/profiles/server/default')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  editBatchThreads(main)
  await pressBack()
  await screen.findByRole('dialog', { name: en('discard-title') })
  expect(
    scrollToSpy,
    'no scrollTo while the dialog asks',
  ).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole('button', { name: en('discard-keep') }))
  await waitFor(() =>
    expect(
      screen.queryByRole('dialog', { name: en('discard-title') }),
    ).toBeNull(),
  )
  expect(scrollToSpy, 'Keep editing calls no scrollTo').not.toHaveBeenCalled()
  expect(
    (
      within(main).getByRole('textbox', {
        name: 'Batch threads',
      }) as HTMLInputElement
    ).value,
    'the edit is still there',
  ).toBe('17')
  expect(
    within(main).getByRole('heading', { level: 3, name: en('server-network') }),
    'the server page is still shown',
  ).toBeTruthy()
  expect(window.scrollY, 'the position is where it was').toBe(0)
})

test('17 U17d.6: Discard goes on as a new entry, from the top: no scrollTo, the Overview h1 focused with no preventScroll', async () => {
  const { main } = await startOverview()
  await visit('#/profiles/server/default')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  editBatchThreads(main)
  await pressBack()
  await screen.findByRole('dialog', { name: en('discard-title') })
  fireEvent.click(screen.getByRole('button', { name: en('discard-confirm') }))
  const h1 = await overviewH1(main)
  await arrived(h1, en('page-title', en('overview-title')))
  expect(scrollToSpy, 'no position is restored').not.toHaveBeenCalled()
  expect(focusedPlain(h1)).toBe(true)
  expect(focusedKeepingScroll(h1)).toBe(false)
})

test('17 U17d.7: without window.navigation, Back scrolls nothing, focuses the h1 as today and throws nothing', async () => {
  const errors: ErrorEvent[] = []
  const onError = (e: ErrorEvent) => errors.push(e)
  window.addEventListener('error', onError)
  Reflect.deleteProperty(window, 'navigation')
  try {
    const { main } = await startOverview()
    scrollY = 600
    await visit('#/instances/default')
    await instanceH1(main)
    scrollY = 200
    await pressBack()
    const h1 = await overviewH1(main)
    await arrived(h1, en('page-title', en('overview-title')))
    expect(scrollToSpy, 'no scrollTo').not.toHaveBeenCalled()
    expect(focusedPlain(h1)).toBe(true)
    expect(errors.map((e) => e.message)).toEqual([])
  } finally {
    window.removeEventListener('error', onError)
  }
})

test('17 U17d.8: Back and Forward add no history entry and call no replaceState', async () => {
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  const replace = vi.spyOn(history, 'replaceState')
  const before = history.length
  await pressBack()
  await overviewH1(main)
  await pressForward()
  await instanceH1(main)
  expect(history.length, 'history.length is unchanged').toBe(before)
  expect(replace, 'no replaceState').not.toHaveBeenCalled()
  replace.mockRestore()
})

test('17 U17d.8: history.scrollRestoration reads manual after start and after each arrival', async () => {
  const { main } = await startOverview()
  expect(history.scrollRestoration).toBe('manual')
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  expect(history.scrollRestoration, 'after a link arrival').toBe('manual')
  scrollY = 200
  await pressBack()
  await overviewH1(main)
  expect(history.scrollRestoration, 'after Back').toBe('manual')
  await pressForward()
  await instanceH1(main)
  expect(history.scrollRestoration, 'after Forward').toBe('manual')
})

test('17 U17d (sign out): the positions are forgotten at Sign out: after signing in again, Back to a page left before restores nothing', async () => {
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  fireEvent.click(screen.getByRole('button', { name: en('session-sign-out') }))
  await within(main).findByRole('heading', {
    level: 1,
    name: en('signin-title'),
  })
  fireEvent.change(
    within(main).getByLabelText(en('signin-username'), { selector: 'input' }),
    { target: { value: 'alice' } },
  )
  fireEvent.change(
    within(main).getByLabelText(en('signin-password'), { selector: 'input' }),
    { target: { value: 'pw' } },
  )
  fireEvent.click(
    within(main).getByRole('button', { name: en('signin-submit') }),
  )
  await overviewH1(main)
  expect(scrolledTo(200), 'nothing restored before Back').toBe(0)
  await pressBack()
  await instanceH1(main)
  expect(scrolledTo(200), 'the position left before Sign out is gone').toBe(0)
})

test('17 U17d (no navigation): history.scrollRestoration is left as it was', async () => {
  Reflect.deleteProperty(window, 'navigation')
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  await pressBack()
  await overviewH1(main)
  expect(history.scrollRestoration, 'untouched').toBe('auto')
})

test('17 U17d.2 (refused Back): a Discard, then Back onto that slot restores nothing of another page', async () => {
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  await visit('#/profiles/server/default')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  editBatchThreads(main)
  await pressBack()
  await screen.findByRole('dialog', { name: en('discard-title') })
  fireEvent.click(screen.getByRole('button', { name: en('discard-confirm') }))
  await within(main).findByRole('heading', { level: 1, name: 'default' })
  scrollToSpy.mockClear()
  await pressBack()
  await flushTasks()
  expect(scrolledTo(600), "the Overview's offset is not another page's").toBe(0)
  expect(scrolledTo(200), 'nothing restored from the other page').toBe(0)
})

test('17 U17d.3 (dirty leave): keeps nothing, an older position under its key included', async () => {
  const { main } = await startOverview()
  // The server page is left clean at 300: that position is stored under its entry.
  await visit('#/profiles/server/default')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  scrollY = 300
  await pressBack()
  await overviewH1(main)
  await pressForward()
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  // Dirty now, left by Back: the dialog holds the leave, Discard goes on.
  editBatchThreads(main)
  await pressBack()
  await screen.findByRole('dialog', { name: en('discard-title') })
  fireEvent.click(screen.getByRole('button', { name: en('discard-confirm') }))
  await flushTasks()
  scrollToSpy.mockClear()
  await pressBack()
  await flushTasks()
  expect(scrolledTo(300), 'the older position is not restored').toBe(0)
})

test('17 U17d.4 (rule): leaving while a hold is still clamped keeps the intended position (Back, Back, Forward, Back)', async () => {
  vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/instances/default')
  await instanceH1(main)
  scrollY = 200
  await visit('#/instances/coder')
  await within(main).findByRole('heading', { level: 1, name: 'coder' })
  pageHeight = 500
  await pressBack()
  await instanceH1(main)
  await pressBack()
  await overviewH1(main)
  const before = scrolledTo(600)
  expect(before, 'the hold is clamped: 600 is asked for').toBeGreaterThan(0)
  await pressForward()
  await instanceH1(main)
  await pressBack()
  await overviewH1(main)
  expect(
    scrolledTo(600),
    'the intended 600 is restored again, not the clamped 0',
  ).toBeGreaterThan(before)
})

test('17 U17d.3 (discard leave): a dirty page left by Back and Discard forgets the position under its entry, and Back there restores nothing', async () => {
  const { main } = await startOverview()
  scrollY = 600
  await visit('#/profiles/server/default')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  // The Overview is left clean at 600: that position sits under its entry.
  await pressBack()
  await overviewH1(main)
  await pressForward()
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  editBatchThreads(main)
  await pressBack()
  await screen.findByRole('dialog', { name: en('discard-title') })
  fireEvent.click(screen.getByRole('button', { name: en('discard-confirm') }))
  await overviewH1(main)
  // Let the queued traversals of the refused Back and the Discard finish first.
  await flushTasks(5)
  scrollToSpy.mockClear()
  await pressBack()
  // The page arrives, then its restoring effect runs: wait for both.
  await within(main).findByRole(
    'heading',
    {
      level: 3,
      name: en('server-network'),
    },
    { timeout: 4000 },
  )
  await flushTasks(5)
  expect(
    scrolledTo(600),
    'the position under the dirty entry is forgotten',
  ).toBe(0)
})

// ── 32 L2.1: the entry key of a same-address arrival ─────────────────────

test('32 L2.1: an old bookmark for the page shown (#/models on #/profiles/model) is no navigation, but the entry it arrives as is the one the page leaves: Back to that entry restores 600 (05b 5b.13, 17 U17d)', async () => {
  const { main } = await startOverview()
  await visit('#/profiles/model')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  // The bookmark is a new entry; the bar is rewritten to the address shown,
  // so the page stays and its entry is the one Back will return to.
  await visit('#/models')
  await flushTasks(3)
  scrollY = 600
  await visit('#/about')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('about-title'),
  })
  await pressBack()
  await within(main).findByRole(
    'table',
    { name: en('model-profiles-title') },
    { timeout: 4000 },
  )
  await flushTasks(5)
  expect(
    scrolledTo(600),
    'Back to the entry the bookmark arrived as scrolls the page to 600',
  ).toBeGreaterThan(0)
})
