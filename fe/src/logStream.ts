// The log's live stream (fe/briefs/71-log-screen.md LG.22, LG.23, LG.26): the
// bff's `GET /api/logs/<log>/stream` read with `fetch` (an EventSource cannot
// send Last-Event-ID on its first request) and parsed as the HTML standard's
// server-sent events are.
import { isRecord, type Reply } from './api.ts'

/** One line of the log as the bff sends it: the UTC time text or null, and the
 * line's text. */
export type LogLine = { time: string | null; text: string }

/** The `lines` of a tail's or an event's body, or null when it is not the
 * contract's shape (71 section 0). */
export function logLines(body: unknown): LogLine[] | null {
  if (!isRecord(body) || !Array.isArray(body.lines)) return null
  const lines: LogLine[] = []
  for (const one of body.lines) {
    if (!isRecord(one)) return null
    if (typeof one.text !== 'string') return null
    if (one.time !== null && typeof one.time !== 'string') return null
    lines.push({ time: one.time, text: one.text })
  }
  return lines
}

/** How long the stream's headers may take; its body has no limit (LG.22). */
const HEADERS_LIMIT_MS = 15_000
/** How long an open stream may bring no byte: three of the bff's heartbeats;
 * a sleeping machine leaves a connection that never ends (129 LW129.21). */
const IDLE_LIMIT_MS = 45_000

/** How a stream ended: `refused`, an answer that is no stream; `failed`, no
 * answer (network or time limit); `ended`, a stream that was answered and then
 * closed or broke. */
export type StreamEnd =
  { kind: 'refused'; reply: Reply } | { kind: 'failed' } | { kind: 'ended' }

export type StreamHandlers = {
  /** The stream was answered 200. */
  open: () => void
  /** A `lines` event; `cursor` is its id, null when it carries none. */
  lines: (lines: LogLine[], cursor: string | null) => void
  /** A `gap` or `restarted` event: lines were skipped. */
  gap: () => void
  /** Bytes arrived, a heartbeat's among them. */
  chunk: () => void
}

/** What the reader of server-sent events raises. */
export type EventHandlers = Pick<StreamHandlers, 'open' | 'chunk'> & {
  /** An event with data: its name, data and id, null when it carries none. */
  event: (name: string, data: string, id: string | null) => void
}

/** Follows one log after `cursor` until the stream ends or `signal` aborts.
 * Nothing is raised once `signal` is aborted. */
export function followLog(
  log: string,
  cursor: string | null,
  signal: AbortSignal,
  on: StreamHandlers,
): Promise<StreamEnd> {
  return followStream(
    `/api/logs/${log}/stream`,
    cursor === null ? {} : { 'Last-Event-ID': cursor },
    signal,
    {
      open: on.open,
      chunk: on.chunk,
      event: (name, data, id) => dispatch(name, data, id, on),
    },
  )
}

/** Reads one stream of server-sent events until it ends or `signal` aborts.
 * Nothing is raised once `signal` is aborted. */
export async function followStream(
  url: string,
  headers: Record<string, string>,
  signal: AbortSignal,
  on: EventHandlers,
): Promise<StreamEnd> {
  const controller = new AbortController()
  const abort = () => controller.abort()
  signal.addEventListener('abort', abort)
  const timer = setTimeout(
    () => controller.abort(new DOMException('timed out', 'TimeoutError')),
    HEADERS_LIMIT_MS,
  )
  let opened = false
  try {
    const reply = await fetch(url, { headers, signal: controller.signal })
    if (reply.status !== 200 || reply.body === null) {
      let body: unknown
      try {
        body = JSON.parse(await reply.text())
      } catch {
        body = undefined
      }
      return {
        kind: 'refused',
        reply: { status: reply.status, ok: reply.ok, body },
      }
    }
    clearTimeout(timer)
    if (signal.aborted) return { kind: 'ended' }
    opened = true
    on.open()
    await readEvents(reply.body, controller, on)
    return { kind: 'ended' }
  } catch {
    return { kind: opened ? 'ended' : 'failed' }
  } finally {
    clearTimeout(timer)
    signal.removeEventListener('abort', abort)
  }
}

/** Reads the body to its end, raising each event the page knows. Lines that
 * start with `:` (the heartbeat) and events of other names are ignored. A
 * silent body is aborted through `controller`. */
async function readEvents(
  body: ReadableStream<Uint8Array>,
  controller: AbortController,
  on: EventHandlers,
): Promise<void> {
  const { signal } = controller
  const reader = body.getReader()
  const decoder = new TextDecoder()
  let pending = ''
  let event = ''
  let data: string[] = []
  let id: string | null = null
  for (;;) {
    const idle = setTimeout(() => controller.abort(), IDLE_LIMIT_MS)
    let read: ReadableStreamReadResult<Uint8Array>
    try {
      read = await reader.read()
    } finally {
      clearTimeout(idle)
    }
    const { done, value } = read
    if (done || signal.aborted) return
    on.chunk()
    pending += decoder.decode(value, { stream: true })
    // A lone CR at the end may be half of a CRLF: it waits for the next chunk.
    const rows = pending.split(/\r\n|\n|\r(?!$)/)
    pending = rows.pop() ?? ''
    for (const row of rows) {
      if (row === '') {
        if (data.length > 0) on.event(event, data.join('\n'), id)
        event = ''
        data = []
        id = null
        continue
      }
      const colon = row.indexOf(':')
      const field = colon < 0 ? row : row.slice(0, colon)
      const text = colon < 0 ? '' : row.slice(colon + 1).replace(/^ /, '')
      if (field === 'event') event = text
      else if (field === 'data') data.push(text)
      else if (field === 'id') id = text
    }
  }
}

function dispatch(
  event: string,
  data: string,
  id: string | null,
  on: StreamHandlers,
): void {
  if (event === 'gap' || event === 'restarted') return on.gap()
  if (event !== 'lines') return
  let body: unknown
  try {
    body = JSON.parse(data)
  } catch {
    return
  }
  const lines = logLines(body)
  if (lines !== null) on.lines(lines, id)
}
