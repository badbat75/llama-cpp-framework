// The names of the profiles, read from GET /api/profiles/names (28 V1e): one
// `{id: name}` map per pool, read at sign-in, on each page change and after a
// create, rename or delete (28 V2a.1). The lists show these names and link the
// ids (28 V2a.2). A read that fails keeps the names it had; the first one that
// fails shows every name as unread. The names are never a reason to sign out:
// the page's own reads do that, and the names read leaves a 401 to them on
// purpose (the names are not the page's data: a 401 keeps the names it had).
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { apiError, call, isRecord, sessionRevoked } from './api.ts'

export type Pool = 'server' | 'instance' | 'model'

/** A refusal of a rename: its key, its args and the status that answered it. */
export type NameRefusal = { key: string; args: string[]; status: number }

/** The three maps of the reply: each profile's id and its name. */
export type ProfileNames = Record<Pool, Record<string, string>>

/** What a page reads: the maps (null until the first read answers), the
 * name of one profile (null when the map has none) and the read again. */
export type NamesView = {
  names: ProfileNames | null
  /** True while a read of the names is in flight (28 V2d: the status says so). */
  reading: boolean
  nameOf: (pool: Pool, id: string) => string | null
  /** Resolves true when the read answered (false: the names kept their last). */
  read: () => Promise<boolean>
}

const EMPTY: ProfileNames = { server: {}, instance: {}, model: {} }

/** One pool's map: the string names only (a null name is no entry). */
function poolOf(value: unknown): Record<string, string> {
  if (typeof value !== 'object' || value === null) return {}
  return Object.fromEntries(
    Object.entries(value).filter(
      (entry): entry is [string, string] => typeof entry[1] === 'string',
    ),
  )
}

/** The three maps, or null when the read did not answer with them. */
async function readNames(): Promise<ProfileNames | null> {
  try {
    const reply = await call('/api/profiles/names')
    if (!reply.ok || typeof reply.body !== 'object' || reply.body === null)
      return null
    const body = reply.body as Record<string, unknown>
    return {
      server: poolOf(body.server),
      instance: poolOf(body.instance),
      model: poolOf(body.model),
    }
  } catch {
    return null
  }
}

/** Renames a profile (28 V2d): `PUT /api/profiles/<pool>/<id>/name`, 'saved'
 * on 2xx, 'signed-out' on 401, 'revoked' on a 403 `session-not-administrator`,
 * a refusal as its key and args, else 'failed'. */
export async function writeName(
  pool: Pool,
  id: string,
  name: string,
): Promise<'saved' | 'signed-out' | 'revoked' | NameRefusal | string> {
  try {
    const reply = await call(
      `/api/profiles/${pool}/${encodeURIComponent(id)}/name`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name }),
      },
    )
    if (reply.ok) return 'saved'
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    const refusal = apiError(reply.body)
    return refusal === null ? 'failed' : { ...refusal, status: reply.status }
  } catch {
    return 'failed'
  }
}

/** A model profile's rename answer (28 V2d.8): the ids of the instances that
 * run it, and the instances that could not take the new name with their keys. */
export type ModelRenamed = {
  running: string[]
  notConverged: { instance: string; key: string; args: string[] }[]
}

/** Renames a model profile: the same route as writeName, answered 200 with
 * `{running, notConverged}` (28 V2d.8). The other answers are writeName's. */
export async function writeModelName(
  id: string,
  name: string,
): Promise<ModelRenamed | 'signed-out' | 'revoked' | NameRefusal | string> {
  try {
    const reply = await call(
      `/api/profiles/model/${encodeURIComponent(id)}/name`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name }),
      },
    )
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    if (!reply.ok) {
      const refusal = apiError(reply.body)
      return refusal === null ? 'failed' : { ...refusal, status: reply.status }
    }
    const body = isRecord(reply.body) ? reply.body : {}
    return {
      running: Array.isArray(body.running)
        ? body.running.filter((one): one is string => typeof one === 'string')
        : [],
      notConverged: Array.isArray(body.notConverged)
        ? body.notConverged.flatMap((row) =>
            isRecord(row) &&
            typeof row.instance === 'string' &&
            typeof row.key === 'string'
              ? [
                  {
                    instance: row.instance,
                    key: row.key,
                    args: Array.isArray(row.args) ? row.args.map(String) : [],
                  },
                ]
              : [],
          )
        : [],
    }
  } catch {
    return 'failed'
  }
}

/** The app's names: read while signed in, again when the page (the hash) moves
 * and whenever `read` is called. A read asked while one is in flight is queued:
 * one more read runs after it, and the caller's promise settles after that one,
 * so the newest answer wins. A sign-out forgets the names and the flight, and an
 * answer that comes back for the session before is dropped. */
export function useNamesStore(signedIn: boolean, page: string): NamesView {
  const [names, setNames] = useState<ProfileNames | null>(null)
  const [reading, setReading] = useState(signedIn)
  const flight = useRef<Promise<boolean> | null>(null)
  const again = useRef(false)
  const session = useRef(0)
  const read = useCallback(() => {
    if (flight.current !== null) {
      again.current = true
      return flight.current
    }
    const go = (): Promise<boolean> => {
      const mine = session.current
      return readNames().then((next) => {
        if (mine !== session.current) return false
        setNames((kept) => next ?? kept ?? EMPTY)
        if (again.current) {
          again.current = false
          return go()
        }
        flight.current = null
        setReading(false)
        return next !== null
      })
    }
    setReading(true)
    flight.current = go()
    return flight.current
  }, [])
  // A sign-out forgets the names: the state is set in render, not in the effect.
  const [wasSignedIn, setWasSignedIn] = useState(signedIn)
  if (wasSignedIn !== signedIn) {
    setWasSignedIn(signedIn)
    if (!signedIn) {
      setNames(null)
      setReading(false)
    }
  }
  useEffect(() => {
    if (!signedIn) {
      session.current += 1
      flight.current = null
      again.current = false
      return
    }
    void read()
  }, [signedIn, page, read])
  return useMemo(
    () => ({
      names,
      reading,
      nameOf: (pool, id) => names?.[pool][id] ?? null,
      read,
    }),
    [names, reading, read],
  )
}

export const NamesContext = createContext<NamesView>({
  names: null,
  reading: false,
  nameOf: () => null,
  read: () => Promise.resolve(false),
})

export function useNames(): NamesView {
  return useContext(NamesContext)
}
