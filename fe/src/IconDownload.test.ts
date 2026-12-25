// The download of the build's icon (resources/download.mjs, for
// generate-llama-ico.mjs): one bad answer of the server must not end a build.
// Here because `xtask test` runs these tests and no others in JavaScript. The
// network and the waits are fakes.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, vi } from 'vitest'
// @ts-expect-error plain JavaScript with no types: `Download` below is its shape
import { download as untyped } from '../../resources/download.mjs'

type Download = (
  url: string,
  fakes: {
    fetch: (url: string, init?: RequestInit) => Promise<Response>
    wait: (ms: number) => Promise<void>
  },
) => Promise<string>

const download = untyped as Download
const ICON = 'https://example.test/icon.svg'

/** A status, the body of a 200, or an error of the network. */
type Answer = number | string | ReadableStream | Error

/** Downloads from a server that gives `answers` in turn, the last one for ever. */
async function run(answers: Answer[]) {
  let tries = 0
  const waits: number[] = []
  const result = await download(ICON, {
    fetch: async (_, init) => {
      const answer = answers[Math.min(tries++, answers.length - 1)]!
      init?.signal?.throwIfAborted()
      if (answer instanceof Error) throw answer
      if (typeof answer !== 'number') return new Response(answer)
      return new Response(answer === 200 ? '<svg/>' : 'an error page', {
        status: answer,
      })
    },
    wait: async (ms) => {
      waits.push(ms)
      if (waits.length > 20) throw new Error('it never gives up')
    },
  }).then(
    (text) => ({ text, error: '' }),
    (e: Error) => ({ text: '', error: e.message }),
  )
  return { ...result, tries, waits }
}

const OFFLINE = new TypeError('fetch failed')

/** A body whose connection is lost after its first bytes. */
const lostMidway = () => {
  let sent = false
  return new ReadableStream({
    pull(body) {
      if (sent) body.error(new TypeError('terminated'))
      else body.enqueue(new TextEncoder().encode('<svg'))
      sent = true
    },
  })
}

// The script keeps what it gets: a wrong body would fail every later build.
test.each<[string, Answer]>([
  ['a 503', 503],
  ['a 429', 429],
  ['a network error', OFFLINE],
  ['a connection lost midway', lostMidway()],
  ['an empty body', ''],
  ['a page that is no svg', '<html>busy</html>'],
])('after %s it waits and tries again', async (_, failure) => {
  const { text, tries, waits } = await run([failure, 200])
  expect(text).toBe('<svg/>')
  expect([tries, waits.length]).toEqual([2, 1])
})

test('each try has 30 s, and one that takes longer is tried again', async () => {
  const late = new DOMException('timed out', 'TimeoutError')
  const limit = vi
    .spyOn(AbortSignal, 'timeout')
    .mockReturnValueOnce(AbortSignal.abort(late))
    .mockReturnValue(new AbortController().signal)
  const { text, tries, waits } = await run([200])
  const limits = limit.mock.calls
  limit.mockRestore()
  expect([text, tries, waits.length]).toEqual(['<svg/>', 2, 1])
  expect(limits).toEqual([[30_000], [30_000]])
})

test('an answer that another try will not change ends it at once, with the remedy', async () => {
  const { error, tries, waits } = await run([404, 200])
  expect([tries, waits.length]).toEqual([1, 0])
  for (const said of ['404', ICON, 'by hand']) expect(error).toContain(said)
})

test.each<[string, Answer]>([
  ['503', 503],
  ['fetch failed', OFFLINE],
  ['<svg', 'an empty page'],
])(
  'it gives up after a few tries, each wait longer, with the remedy: %s',
  async (reason, failure) => {
    const { error, tries, waits } = await run([failure])
    expect(tries).toBeGreaterThanOrEqual(3)
    expect(waits).toHaveLength(tries - 1)
    expect(waits[0]).toBeGreaterThan(0)
    expect(waits.slice(1).every((ms, i) => ms > waits[i]!)).toBe(true)
    const total = waits.reduce((sum, ms) => sum + ms, 0)
    expect(total, 'milliseconds in all').toBeLessThanOrEqual(60_000)
    for (const said of [reason, ICON, 'by hand']) expect(error).toContain(said)
  },
)

// Read as text: it loads sharp, which only a build installs.
test('the icon script downloads this way only', () => {
  const script = readFileSync(
    join(import.meta.dirname, '../../resources/generate-llama-ico.mjs'),
    'utf8',
  )
  expect(script.includes('download(BRAND_URL'), 'it calls it').toBe(true)
  expect(script.includes('fetch('), 'it fetches on its own').toBe(false)
})
