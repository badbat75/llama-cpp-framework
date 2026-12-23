// The harness of the log window's suites (brief 129): the fake bff with every
// request recorded, the log's tail and stream scripted, and the little the
// suites share. Test code only.
import { act, fireEvent, screen, within } from '@testing-library/react'
import { vi } from 'vitest'
import { en, fakeBff, reply, type BffOptions } from './bff.ts'
import { fakeStream } from './stream.ts'

export type Line = { time: string | null; text: string }

export const line = (text: string, time = '2026-12-10T12:00:01Z'): Line => ({
  time,
  text,
})
export const many = (n: number, from = 0): Line[] =>
  Array.from({ length: n }, (_, i) => line(`n${from + i}`))

export const LINES: Line[] = [line('alpha'), line('beta')]

export type Answer = (init?: RequestInit) => Response | Promise<Response>

export const tail =
  (lines: Line[] = LINES, cursor: string | null = 'c1'): Answer =>
  () =>
    reply(200, { lines, cursor, truncated: false })

export const refuse =
  (status: number, key: string): Answer =>
  () =>
    reply(status, { key, args: [] })

export const offline: Answer = () => Promise.reject(new TypeError('offline'))

export type Stream = ReturnType<typeof fakeStream>

/** Tail reads take `tails` in turn and stream requests `streams` in turn (the
 * last tail repeats; a stream request with no answer left opens). `seen` is
 * every path asked, the log's and the others. */
export function wire({
  tails = [tail()],
  streams = [],
  downloads = [],
  options = {},
}: {
  tails?: Answer[]
  streams?: Answer[]
  downloads?: Answer[]
  options?: BffOptions
} = {}) {
  const bff = fakeBff(options)
  const inner = bff.fetch
  const seen: string[] = []
  const open: Stream[] = []
  const asked: { cursor: string | null; signal: AbortSignal | undefined }[] = []
  const tailReads: string[] = []
  let t = 0
  let s = 0
  let d = 0
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url =
        input instanceof Request
          ? input.url
          : String(input instanceof URL ? input.href : input)
      const path = url.replace(/^https?:\/\/[^/]+/, '')
      seen.push(path)
      if (!path.startsWith('/api/logs/')) return inner(input, init)
      if (path.endsWith('/stream')) {
        asked.push({
          cursor: new Headers(init?.headers).get('Last-Event-ID'),
          signal: init?.signal ?? undefined,
        })
        const answer = streams[s++]
        if (answer !== undefined) return Promise.resolve(answer(init))
        const stream = fakeStream()
        open.push(stream)
        return Promise.resolve(stream.respond(init))
      }
      if (path.endsWith('/download')) {
        const answer = downloads[Math.min(d++, downloads.length - 1)]
        return Promise.resolve(answer!(init))
      }
      tailReads.push(path)
      return Promise.resolve(tails[Math.min(t++, tails.length - 1)]!(init))
    }),
  )
  return { bff, seen, streams: open, asked, tailReads }
}

export const main = () => screen.getByRole('main')
export const box = () => document.querySelector<HTMLElement>('.logs-box')
export const texts = () =>
  Array.from(box()!.querySelectorAll('.log-line')).map(
    (l) => l.lastElementChild!.textContent,
  )
export const follow = () =>
  within(main()).getByRole('switch', {
    name: en('logs-follow'),
  }) as HTMLInputElement
/** The visually hidden status of the user's acts (LW129.15). */
export const status = () => main().querySelector('p.logs-status')!.textContent
/** The connection's line in the strip, '' when empty. */
export const strip = () =>
  main().querySelector('.logs-strip [role="status"]')!.textContent
export const alertText = () => main().querySelector('p.logs-alert')!.textContent
export const filterField = () =>
  within(main()).getByRole('searchbox', { name: en('logs-filter-label') })
export const type = (value: string) =>
  fireEvent.change(filterField(), { target: { value } })

/** Writes to a stream inside act. */
export async function push(stream: Stream, ...chunks: string[]) {
  await act(async () => {
    for (const c of chunks) stream.send(c)
  })
}

/** 20 px a row in a 100 px box, `top` clamped as a browser clamps it; opens
 * at the end with one scroll event there. `smooth` counts smooth scrolls,
 * `writes` every move the page makes itself (`set` is the reader's). */
export function geometry() {
  const el = box()!
  let top = 0
  let smooth = 0
  let writes = 0
  let view = 100
  const height = () => el.querySelectorAll('.log-line').length * 20
  const clamp = (v: number) => Math.max(0, Math.min(v, height() - view))
  Object.defineProperties(el, {
    scrollHeight: { configurable: true, get: height },
    clientHeight: { configurable: true, get: () => view },
    scrollTop: {
      configurable: true,
      get: () => (top = clamp(top)),
      set: (v: number) => {
        writes++
        top = clamp(v)
      },
    },
    scrollTo: {
      configurable: true,
      value: (a: ScrollToOptions | number, b?: number) => {
        if (typeof a !== 'number' && a.behavior === 'smooth') smooth++
        writes++
        top = clamp(typeof a === 'number' ? (b ?? 0) : (a.top ?? top))
      },
    },
  })
  top = clamp(height())
  fireEvent.scroll(el)
  return {
    set(v: number) {
      top = clamp(v)
      fireEvent.scroll(el)
    },
    /** The box's own height changes (a window resize): no scroll of anyone. */
    view(v: number) {
      view = v
    },
    get top() {
      return (top = clamp(top))
    },
    get end() {
      return height() - view
    },
    get smooth() {
      return smooth
    },
    get writes() {
      return writes
    },
  }
}

export function showTab(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  Object.defineProperty(document, 'hidden', {
    configurable: true,
    get: () => state === 'hidden',
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

/** Fills the sign-in form inside `scope` and submits it. */
export function signIn(scope: HTMLElement) {
  const form = within(scope)
  fireEvent.change(form.getByLabelText(en('signin-username')), {
    target: { value: 'alice' },
  })
  fireEvent.change(
    form.getByLabelText(en('signin-password'), { selector: 'input' }),
    { target: { value: 'secret' } },
  )
  fireEvent.click(form.getByRole('button', { name: en('signin-submit') }))
}
