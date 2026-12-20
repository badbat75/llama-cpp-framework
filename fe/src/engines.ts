// The engines the node runs (brief 98.1, fe/briefs/98-strata-web-ui.md): read
// from GET /api/engines once for the session, at sign-in, and again only by Read
// again (98.2). The answer is the engines' ids, llama.cpp first. A read that
// fails, or answers no list, leaves llama.cpp alone and says so (`unread`), so the
// creates behave as on a node with one engine. The engine rule (98.7) lives here
// too: an object's engine is shown when the node has two engines or the object's
// engine is not llama.cpp.
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { call, isRecord } from './api.ts'
import { t } from './strings.ts'

/** The engine every object is made for until another is named. */
export const LLAMA = 'llama.cpp'

/** Strata, the second engine (ARCHITECTURE.md "Strata as the second engine"). */
export const STRATA = 'strata'

export type EnginesView = {
  /** The engine ids the node runs, llama.cpp first; llama.cpp alone until read. */
  ids: string[]
  /** True when the last read failed or answered no list (98.2). */
  unread: boolean
  /** Resolves true when the read answered (false: the list kept its last). */
  read: () => Promise<boolean>
  /** Reads the engines once for the session, unless they were read already. */
  ensure: () => void
  /** The engine's display name: the strings text, else the id (98.1). */
  engineName: (id: string) => string
  /** The engine rule: shown with two engines, or when the engine is not llama.cpp. */
  showEngine: (id: string) => boolean
}

/** The display name of an engine id: its strings text, else the id itself. */
export function engineName(id: string): string {
  if (id === LLAMA) return t('engine-name-llama.cpp')
  if (id === STRATA) return t('engine-name-strata')
  return id
}

/** One form of a model profile: its engine, and whether the node runs it. */
export type EngineEntry = { id: string; available: boolean }

/** A model list row's forms (NB7, brief 121): its `engines`, each entry an
 *  object with a string `id` and a boolean `available`, else null when one is
 *  not; a row with no `engines` (a bff from before NB7) has the one form its
 *  `engine` and `engineAvailable` name, llama.cpp and available by default. */
export function engineEntries(
  row: Record<string, unknown>,
): EngineEntry[] | null {
  if (row.engines === undefined)
    return [
      {
        id: typeof row.engine === 'string' ? row.engine : LLAMA,
        available: row.engineAvailable !== false,
      },
    ]
  if (!Array.isArray(row.engines)) return null
  const entries: EngineEntry[] = []
  for (const e of row.engines) {
    if (
      !isRecord(e) ||
      typeof e.id !== 'string' ||
      typeof e.available !== 'boolean'
    )
      return null
    entries.push({ id: e.id, available: e.available })
  }
  return entries
}

/** The engine rule (98.7): one reading for every page and list. */
export function showEngineOf(ids: string[], id: string): boolean {
  return ids.length >= 2 || id !== LLAMA
}

/** A name with its engine after it on a node that runs two engines (98.6):
 * "{name} ({engine})". On a node with llama.cpp alone the name stands alone
 * (98.11: no suffix). */
export function engineLabel(
  view: Pick<EnginesView, 'ids' | 'engineName'>,
  name: string,
  engine: string,
): string {
  return view.ids.length >= 2
    ? t('engine-suffix', name, view.engineName(engine))
    : name
}

/** The ids of a GET /api/engines answer, or null when it holds no list. */
function idsOf(body: unknown): string[] | null {
  if (!Array.isArray(body)) return null
  const ids = body
    .filter(isRecord)
    .map((row) => row.id)
    .filter((id): id is string => typeof id === 'string' && id !== '')
  return ids.length === 0 ? null : ids
}

/** The engines' ids, or null when the read did not answer with them. */
async function readEngines(): Promise<string[] | null> {
  try {
    const reply = await call('/api/engines')
    if (!reply.ok) return null
    return idsOf(reply.body)
  } catch {
    return null
  }
}

/** The app's engines: read once for the session, the first time a page that
 * needs them mounts (`useEngines`); `read` reads again (Read again, 98.2). */
export function useEnginesStore(signedIn: boolean): EnginesView {
  const [ids, setIds] = useState<string[]>([LLAMA])
  const [unread, setUnread] = useState(false)
  const asked = useRef(false)
  const read = useCallback(async () => {
    const next = await readEngines()
    if (next === null) {
      setUnread(true)
      return false
    }
    setIds(
      next.includes(LLAMA)
        ? [LLAMA, ...next.filter((id) => id !== LLAMA)]
        : next,
    )
    setUnread(false)
    return true
  }, [])
  // A sign-out asks again at the next sign-in.
  useEffect(() => {
    if (!signedIn) asked.current = false
  }, [signedIn])
  const ensure = useCallback(() => {
    if (!signedIn || asked.current) return
    asked.current = true
    void read()
  }, [signedIn, read])
  return useMemo(
    () => ({
      ids,
      unread,
      read,
      ensure,
      engineName,
      showEngine: (id: string) => showEngineOf(ids, id),
    }),
    [ids, unread, read, ensure],
  )
}

export const EnginesContext = createContext<EnginesView>({
  ids: [LLAMA],
  unread: false,
  read: () => Promise.resolve(false),
  ensure: () => undefined,
  engineName,
  showEngine: (id) => showEngineOf([LLAMA], id),
})

/** The engines, read for the session when the calling page mounts. */
export function useEngines(): EnginesView {
  const view = useContext(EnginesContext)
  const { ensure } = view
  useEffect(() => {
    ensure()
  }, [ensure])
  return view
}
