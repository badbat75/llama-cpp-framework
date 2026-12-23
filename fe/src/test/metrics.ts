// Shared by the node page's and the metric window's suites (brief 130): the
// history answered by its query, and the node page's tiles. Test code only.
import { vi } from 'vitest'
import { fakeBff, type BffOptions } from './bff.ts'

export type HistoryRead = { series: string; range: string; poll: boolean }
export type HistoryAnswer = (read: HistoryRead) => Response | Promise<Response>

/** The fake bff with the history answered by the query; `history.answer` can
 * be changed while the page runs, `history.reads` is every history read. */
export function historyBff(answer: HistoryAnswer, options: BffOptions = {}) {
  const bff = fakeBff(options)
  const inner = bff.fetch
  const history = { answer, reads: [] as HistoryRead[] }
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url =
        input instanceof Request
          ? input.url
          : String(input instanceof URL ? input.href : input)
      const path = url.replace(/^https?:\/\/[^/]+/, '')
      const sent = inner(input, init)
      if (!path.startsWith('/api/node/metrics/history')) return sent
      // The fake's own answer is left alone: `inner` only records the call.
      void sent.catch(() => undefined)
      const query = new URLSearchParams(path.split('?')[1] ?? '')
      const read = {
        series: query.get('series') ?? '',
        range: query.get('range') ?? '',
        poll: query.get('poll') === '1',
      }
      history.reads.push(read)
      return Promise.resolve(history.answer(read))
    }),
  )
  return { bff, history }
}

/** An element's text as seen: without the visually hidden words and without
 * what is hidden from the tree, the spaces folded. */
export function shownText(el: Element): string {
  const copy = el.cloneNode(true) as Element
  for (const hidden of copy.querySelectorAll(
    '.visually-hidden, [aria-hidden="true"]',
  ))
    hidden.remove()
  return (copy.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** A row's or a tile's label. */
export const labelOf = (el: Element): string =>
  shownText(el.querySelector('p.metric-name') ?? el.querySelector('p') ?? el)

/** The figure and the temperature of a tile, or the text of a row. */
export const textOf = (el: Element): string =>
  shownText(
    el.querySelector('p.metric-figures') ?? el.querySelectorAll('p')[1] ?? el,
  )

/** The muted words of a tile's figures line or of a row, else null. */
export function mutedOf(el: Element): string | null {
  const figures = el.querySelector('p.metric-figures')
  const muted = figures?.matches('.muted')
    ? figures
    : (figures ?? el).querySelector(figures ? '.muted' : 'p.muted')
  return muted ? shownText(muted) : null
}

/** The tiles that follow the heading with these words, up to the next h2 or
 * h3: a card's under its h3, the System's under its h2. */
export function tilesUnder(main: Element, heading: string): HTMLElement[] {
  const head = [...main.querySelectorAll('h2, h3')].find(
    (h) => (h.textContent ?? '').trim() === heading,
  )
  const out: HTMLElement[] = []
  for (let el = head?.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.matches('h2, h3')) break
    if (el.matches('div.metric')) out.push(el as HTMLElement)
    else out.push(...el.querySelectorAll<HTMLElement>('div.metric'))
  }
  return out
}

/** A tile as `label: figures`. */
export const tileLine = (tile: Element): string =>
  `${labelOf(tile)}: ${textOf(tile)}`
