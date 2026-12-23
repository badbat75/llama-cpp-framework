// A streamed `fetch` answer for the log screen's Follow (brief 71 LG.22):
// a 200 `text/event-stream` whose body the test writes chunk by chunk, ends
// or breaks. As fetch does, aborting the request errors the body.

/** The wire of one `lines` event, as the bff writes it: no `id:` line when
 * the batch has no cursor. */
export function linesEvent(
  id: string | null,
  lines: { time: string | null; text: string }[],
): string {
  const head = id === null ? '' : `id: ${id}\n`
  return `event: lines\n${head}data: ${JSON.stringify({ lines })}\n\n`
}

/** The wire of one `traffic` event of the gateway's live traffic (brief 132). */
export function trafficEvent(frame: unknown): string {
  return `event: traffic\ndata: ${JSON.stringify(frame)}\n\n`
}

export const GAP_EVENT = 'event: gap\ndata: {}\n\n'
export const HEARTBEAT = ': heartbeat\n\n'
export const RESTARTED_EVENT = 'event: restarted\ndata: {}\n\n'

export function fakeStream() {
  const encoder = new TextEncoder()
  let controller!: ReadableStreamDefaultController<Uint8Array>
  let cancelled = false
  let signal: AbortSignal | undefined
  const body = new ReadableStream<Uint8Array>({
    start(c) {
      controller = c
    },
    cancel() {
      cancelled = true
    },
  })
  return {
    /** The 200 answer to a request made with `init`. */
    respond(init?: RequestInit): Response {
      signal = init?.signal ?? undefined
      signal?.addEventListener('abort', () => controller.error(signal?.reason))
      return new Response(body, {
        status: 200,
        headers: { 'Content-Type': 'text/event-stream' },
      })
    },
    /** One chunk: text, or bytes for a split inside a character. */
    send(chunk: string | Uint8Array): void {
      controller.enqueue(
        typeof chunk === 'string' ? encoder.encode(chunk) : chunk,
      )
    },
    /** The server closes the stream. */
    end(): void {
      controller.close()
    },
    /** The connection breaks mid-body. */
    fail(): void {
      controller.error(new TypeError('network error'))
    },
    /** The page let go of the stream: aborted or cancelled. */
    get closed(): boolean {
      return cancelled || (signal?.aborted ?? false)
    },
  }
}
