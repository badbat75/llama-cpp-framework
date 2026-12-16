// Brief 96, sub-slice A (fe/briefs/96-configuration-enabled.md, criteria 96.4
// and 96.9): the client function that writes one entry's switch. It is the one
// place the route is named (96.4), its body is `{"enabled"}` only (the route
// takes no revision), and the page reads its answer as the other entry writes
// do. The stub in `entryEnabled.ts` answers a throw until the coder builds it.
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import { setEntryEnabled } from './entryEnabled.ts'

const PROFILE = 'coder'
const ENTRY = '5e6f7a8b'
const PATH = `/api/profiles/instance/${PROFILE}/models/${ENTRY}/enabled`

/** A JSON reply of `status` with `body`, as the bff answers it. */
function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  })
}

/** The fetch mock of one test: `answer` is its reply to every call. */
function stubFetch(answer: () => Response | Promise<Response>) {
  const fetch = vi.fn(async () => answer())
  vi.stubGlobal('fetch', fetch)
  return fetch
}

beforeEach(() => {
  vi.unstubAllGlobals()
})

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('96.4: the one write of a switch', () => {
  test('96.4: a disable sends one PUT to the entry enabled route, body {"enabled": false} and nothing else', async () => {
    const fetch = stubFetch(() => json(200, { running: [], notConverged: [] }))
    await setEntryEnabled(PROFILE, ENTRY, false)
    expect(fetch, 'one request').toHaveBeenCalledTimes(1)
    const [url, init] = fetch.mock.calls[0] as unknown as [string, RequestInit]
    expect(url, 'the route of the entry').toBe(PATH)
    expect(init.method, 'a PUT').toBe('PUT')
    expect(
      JSON.parse(String(init.body)),
      'only the flag: the route takes no revision',
    ).toEqual({ enabled: false })
  })

  test('96.4: an enable sends {"enabled": true} to the same route', async () => {
    const fetch = stubFetch(() => json(200, { running: [], notConverged: [] }))
    await setEntryEnabled(PROFILE, ENTRY, true)
    const [url, init] = fetch.mock.calls[0] as unknown as [string, RequestInit]
    expect(url).toBe(PATH)
    expect(JSON.parse(String(init.body))).toEqual({ enabled: true })
  })

  test('96.4: the profile and the entry are encoded as path segments', async () => {
    const fetch = stubFetch(() => json(200, { running: [], notConverged: [] }))
    await setEntryEnabled('my profile', 'Qwen3-27B/cp01', true)
    const [url] = fetch.mock.calls[0] as unknown as [string, RequestInit]
    expect(url).toBe(
      '/api/profiles/instance/my%20profile/models/Qwen3-27B%2Fcp01/enabled',
    )
  })
})

describe('96.9: the answers of the write', () => {
  test('96.9: a 200 answer comes back with its status and its running list', async () => {
    stubFetch(() => json(200, { running: ['default'], notConverged: [] }))
    const reply = await setEntryEnabled(PROFILE, ENTRY, false)
    expect(reply.status).toBe(200)
    expect(reply.body, 'the affected answer, as the bff gives it').toEqual({
      running: ['default'],
      notConverged: [],
    })
  })

  test('96.9: a 401 comes back as the reply, not thrown, so the page can offer Sign in', async () => {
    stubFetch(() => json(401, { key: 'session-required', args: [] }))
    const reply = await setEntryEnabled(PROFILE, ENTRY, false)
    expect(reply.status).toBe(401)
    expect(reply.body).toEqual({ key: 'session-required', args: [] })
  })

  test('96.9: a 403 comes back with its key, session-not-administrator', async () => {
    stubFetch(() => json(403, { key: 'session-not-administrator', args: [] }))
    const reply = await setEntryEnabled(PROFILE, ENTRY, false)
    expect(reply.status).toBe(403)
    expect(reply.body).toEqual({
      key: 'session-not-administrator',
      args: [],
    })
  })

  test('96.9: a 404 comes back with no-instance-profile-model (the entry went)', async () => {
    stubFetch(() => json(404, { key: 'no-instance-profile-model', args: [] }))
    const reply = await setEntryEnabled(PROFILE, ENTRY, false)
    expect(reply.status).toBe(404)
    expect(reply.body).toEqual({
      key: 'no-instance-profile-model',
      args: [],
    })
  })

  test('96.9: a 409 comes back with its key and its args (several Shadows named alike)', async () => {
    stubFetch(() =>
      json(409, {
        key: 'instance-profile-model-several',
        args: ['5e6f7a8b', '9c0d1e2f'],
      }),
    )
    const reply = await setEntryEnabled(PROFILE, ENTRY, false)
    expect(reply.status).toBe(409)
    expect(reply.body).toEqual({
      key: 'instance-profile-model-several',
      args: ['5e6f7a8b', '9c0d1e2f'],
    })
  })

  test('96.9: a 500 comes back as the reply, a body that is not JSON reads as undefined', async () => {
    stubFetch(() => new Response('<html>oops</html>', { status: 500 }))
    const reply = await setEntryEnabled(PROFILE, ENTRY, false)
    expect(reply.status).toBe(500)
    expect(reply.body, 'no JSON body, no error key to show').toBeUndefined()
  })

  test('96.9: a service that cannot be reached rejects, so the write is never shown as done', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new TypeError('Failed to fetch')
      }),
    )
    await expect(setEntryEnabled(PROFILE, ENTRY, false)).rejects.toThrow(
      'Failed to fetch',
    )
  })
})
