// The live traffic window on a fake clock, with the streams it opens in the
// test's hands, for the suites of briefs 134 (LT6b) and 135.
import { act, render, screen } from '@testing-library/react'
import { expect, vi } from 'vitest'
import App from '../App.tsx'
import {
  en,
  fakeBff,
  navigate,
  quiet,
  reply,
  SETTINGS,
  type BffOptions,
  type SettingsBody,
} from './bff.ts'
import { fakeStream, trafficEvent } from './stream.ts'

export const CHAT = '/v1/chat/completions'
export const RESPONSES = '/v1/responses'
export const EMBEDDINGS = '/v1/embeddings'
export const MODELS = '/v1/models'
export const SWIFT = 'Swift-Qwen4-35B-A3B-Q8_K_XL'
export const EMBED = 'Qwen3-Embedding-0.6B-Q8_0'
export const S = '0f902a3d'
export const E = '39740683'

export type Obj = Record<string, unknown>

export const inst = (over: Obj = {}): Obj => ({
  id: S,
  engine: 'strata',
  label: null,
  port: 23622,
  state: 'active',
  health: 'up',
  listed: true,
  routed: true,
  startable: false,
  switching: null,
  endpoints: [CHAT, RESPONSES],
  service: `strata@${S}`,
  ...over,
})
export const embedder = (over: Obj = {}) =>
  inst({
    id: E,
    engine: 'llama.cpp',
    port: 23621,
    endpoints: [EMBEDDINGS],
    service: `llama.cpp@${E}`,
    ...over,
  })
export const model = (name: string, instances: Obj[]) => ({
  name,
  available: true,
  instances,
})
/** One path: chat, responses, embeddings, and /models answered by the
 * gateway. */
export const routes = (...models: ReturnType<typeof model>[]) => ({
  paths: [
    {
      path: '/v1',
      endpoints: [CHAT, RESPONSES, EMBEDDINGS, MODELS],
      answeredByGateway: [MODELS],
      models,
    },
  ],
})
export const TWO = routes(model(SWIFT, [inst()]), model(EMBED, [embedder()]))

/** One traffic row of a frame; the counts are 0 unless given. */
export const row = (over: Obj = {}): Obj => ({
  path: CHAT,
  model: SWIFT,
  engine: 'strata',
  id: S,
  queued: 0,
  receiving: 0,
  held: 0,
  reading: 0,
  working: 0,
  answering: 0,
  sent: 0,
  answered: 0,
  ...over,
})
export const speeds = (over: Obj = {}): Obj => ({
  engine: 'strata',
  id: S,
  model: SWIFT,
  readingRate: null,
  answeringRate: null,
  lastReadingRate: null,
  lastAnsweringRate: null,
  ...over,
})
export const frame = (traffic: unknown[] = [], engines: unknown[] = []) => ({
  traffic,
  engines,
})

export const ON: SettingsBody = {
  ...SETTINGS,
  gateway: { installed: true, enabled: true, state: 'active' },
}

// Node's, under a fake clock still real; the app config has no Node types.
declare const setImmediate: (done: (value?: unknown) => void) => void

export async function settle() {
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
}

export async function step(ms: number) {
  for (let left = ms; left > 0; left -= 250) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(250, left))
    })
    await settle()
  }
}

/** Arrives at `#/traffic` from `#/`, on a fake clock. */
export async function openTraffic(
  options: BffOptions & { body?: () => unknown } = {},
) {
  const { body = () => TWO, ...rest } = options
  const streams: ReturnType<typeof fakeStream>[] = []
  const bff = fakeBff({
    settings: ON,
    gatewayRoutes: () => reply(200, body()),
    gatewayTraffic: (init) => {
      const s = fakeStream()
      streams.push(s)
      return s.respond(init)
    },
    ...rest,
  })
  const view = render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
      'performance',
      'requestAnimationFrame',
      'cancelAnimationFrame',
    ],
  })
  navigate('#/traffic')
  for (let n = 0; n < 5; n++) await settle()
  /** Sends one frame on the newest stream. */
  const send = async (f: unknown) => {
    expect(streams.length, 'the traffic stream was opened').toBeGreaterThan(0)
    streams.at(-1)!.send(trafficEvent(f))
    await settle()
    await step(250)
  }
  return { bff, streams, send, view }
}

export const main = () => document.querySelector<HTMLElement>('main')!
export const all = (selector: string, el: Element = main()) =>
  Array.from(el.querySelectorAll<HTMLElement>(selector))
export const text = (el: Element | null | undefined) =>
  el?.textContent?.replace(/\s+/g, ' ').trim() ?? ''
export const block = (heading: string) => {
  const found = all('div.gateway-path').find(
    (b) => text(b.querySelector('h2')) === heading,
  )
  expect(found, `the path ${heading}`).toBeDefined()
  return found!
}
