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
import { call } from './api.ts'

export type Pool = 'server' | 'instance' | 'model'

/** The three maps of the reply: each profile's id and its name. */
export type ProfileNames = Record<Pool, Record<string, string>>

/** What a page reads: the maps (null until the first read answers), the
 * name of one profile (null when the map has none) and the read again. */
export type NamesView = {
  names: ProfileNames | null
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

/** The app's names: read while signed in, again when the page (the hash) moves
 * and whenever `read` is called. A read asked while one is in flight is queued:
 * one more read runs after it, and the caller's promise settles after that one,
 * so the newest answer wins. A sign-out forgets the names and the flight, and an
 * answer that comes back for the session before is dropped. */
export function useNamesStore(signedIn: boolean, page: string): NamesView {
  const [names, setNames] = useState<ProfileNames | null>(null)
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
        return next !== null
      })
    }
    flight.current = go()
    return flight.current
  }, [])
  // A sign-out forgets the names: the state is set in render, not in the effect.
  const [wasSignedIn, setWasSignedIn] = useState(signedIn)
  if (wasSignedIn !== signedIn) {
    setWasSignedIn(signedIn)
    if (!signedIn) setNames(null)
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
      nameOf: (pool, id) => names?.[pool][id] ?? null,
      read,
    }),
    [names, read],
  )
}

export const NamesContext = createContext<NamesView>({
  names: null,
  nameOf: () => null,
  read: () => Promise.resolve(false),
})

export function useNames(): NamesView {
  return useContext(NamesContext)
}
