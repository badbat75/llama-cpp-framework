// The host and what is installed on it, read from the bff's GET /api/node
// (fe/briefs/13-node-about.md, section 0, and fe/briefs/18-about-node-info.md,
// section 0): the node page reads it at every arrival. The reply answers
// 200 with `os`, `vulkan` and `gpus` null when the manager did not answer, so
// every one of them is read as a fact the reply may not carry. The page's
// Gateway row reads the gateway's state from GET /api/gateway/enabled beside
// it (fe/briefs/64-small-leftovers.md, 64 LO.1).
import { call, isRecord, sessionEnded, sessionRevoked } from './api.ts'
import { t } from './strings.ts'

/** One GPU backend package: its suffix, and its version, null when unknown. */
export type NodeBackend = { name: string; version: string | null }

/** One installed engine: its id, its package version, its backend packages. */
export type NodeEngine = {
  engine: string
  version: string | null
  backends: NodeBackend[]
}

/** The operating system: each part null when the reply does not carry it. */
export type NodeOs = {
  name: string | null
  version: string | null
  kernel: string | null
}

/** What Vulkan reports for one device: both null below Vulkan 1.2 without
 * `VK_KHR_driver_properties`. */
export type NodeGpuVulkan = { driver: string | null; info: string | null }

/** One card's live VRAM, in MiB (fe/briefs/70-node-metrics.md, MT.1). */
export type NodeGpuMemory = { totalMib: number; usedMib: number }

/** One GPU, as the engine's probe saw it, in bus order. A null `version` means
 * the driver sets no module version, so its version is the kernel's; a null
 * `driver` means nothing is bound to the device; a null `vulkan` with the
 * reply's `vulkan` "ok" means Vulkan did not see this device. */
export type NodeGpu = {
  pci: string | null
  vendor: string | null
  name: string | null
  driver: string | null
  version: string | null
  vulkan: NodeGpuVulkan | null
}

/** What the node's Vulkan device list answered. */
export type NodeVulkan = 'ok' | 'none' | 'failed'

/** The host: its name, the framework's version, the installed engines, the
 * operating system, Vulkan and the GPUs. */
export type NodeInfo = {
  name: string
  version: string | null
  engines: NodeEngine[]
  os: NodeOs | null
  vulkan: NodeVulkan | null
  gpus: NodeGpu[] | null
  /** The bff's own answer about the manager: the key of its `nodeInfo`, null
   * when the manager answered. */
  nodeInfoKey: string | null
}

/** A version as the reply sends it: the string, null for anything else (the
 * bff sends null for an empty version file). */
function versionIn(value: unknown): string | null {
  return typeof value === 'string' && value !== '' ? value : null
}

/** Text as the reply sends it: the string, null when it is not one or holds
 * nothing but spaces (18 AN.3, AN.7, AN.15). */
export function textIn(value: unknown): string | null {
  return typeof value === 'string' && value.trim() !== '' ? value : null
}

/** The operating system of the reply: an object of the three parts, each null
 * when the reply does not carry it; null when it is not an object (an older
 * bff, or the manager down). The version reply carries the same block
 * (fe/briefs/18-about-node-info.md, section 0), so it is read the same way. */
export function osIn(value: unknown): NodeOs | null {
  if (!isRecord(value)) return null
  return {
    name: textIn(value.name),
    version: textIn(value.version),
    kernel: textIn(value.kernel),
  }
}

/** What Vulkan answered: one of the three words, null for anything else. */
function vulkanIn(value: unknown): NodeVulkan | null {
  return value === 'ok' || value === 'none' || value === 'failed' ? value : null
}

/** What Vulkan reports for one device: the object of the two parts, null when
 * it is not an object (the probe has nothing for this device). */
function gpuVulkanIn(value: unknown): NodeGpuVulkan | null {
  if (!isRecord(value)) return null
  return { driver: textIn(value.driver), info: textIn(value.info) }
}

/** One MiB figure: a finite number of at least 0, null for anything else
 * (52.1). */
function mibIn(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0
    ? value
    : null
}

/** One card's live VRAM: the two figures when both are readings, null when the
 * reply carries no reading (52.1). */
function memoryIn(value: unknown): NodeGpuMemory | null {
  if (!isRecord(value)) return null
  const totalMib = mibIn(value.totalMib)
  const usedMib = mibIn(value.usedMib)
  return totalMib === null || usedMib === null ? null : { totalMib, usedMib }
}

/** One GPU row: every field as text, null when the reply does not carry it. */
function gpuIn(value: unknown): NodeGpu {
  const item = value as Record<string, unknown>
  return {
    pci: textIn(item.pci),
    vendor: textIn(item.vendor),
    name: textIn(item.name),
    driver: textIn(item.driver),
    version: textIn(item.version),
    vulkan: gpuVulkanIn(item.vulkan),
  }
}

/** The GPU rows, in the reply's order, the items that are not objects left
 * out; null when the reply has no GPU list (18 AN.7: the page says the
 * manager did not answer). */
function gpusIn(value: unknown): NodeGpu[] | null {
  if (!Array.isArray(value)) return null
  const gpus: NodeGpu[] = []
  for (const item of value) {
    if (!isRecord(item)) continue
    gpus.push(gpuIn(item))
  }
  return gpus
}

/** The key of the bff's `nodeInfo`, the words for why the manager's facts are
 * missing; null when the reply carries none (18 AN.7). */
function nodeInfoKeyIn(value: unknown): string | null {
  if (!isRecord(value)) return null
  return textIn(value.key)
}

/** The backend items with a name, in the reply's order; the rest are left out
 * (13 N.10). A missing list is the empty one: a CPU-only engine. */
function backendsIn(value: unknown): NodeBackend[] {
  if (!Array.isArray(value)) return []
  const backends: NodeBackend[] = []
  for (const item of value) {
    if (!isRecord(item)) continue
    const name = item.name
    if (typeof name !== 'string' || name === '') continue
    backends.push({ name, version: versionIn(item.version) })
  }
  return backends
}

/** The engine items with a name, in the reply's order; the rest are left out.
 * null when the reply has no engine list at all: a malformed reply (13 N.10). */
function enginesIn(value: unknown): NodeEngine[] | null {
  if (!Array.isArray(value)) return null
  const engines: NodeEngine[] = []
  for (const item of value) {
    if (!isRecord(item)) continue
    const engine = item.engine
    if (typeof engine !== 'string' || engine === '') continue
    engines.push({
      engine,
      version: versionIn(item.version),
      backends: backendsIn(item.backends),
    })
  }
  return engines
}

/**
 * The host, from the reply: `node` null when the reply says nothing to show
 * (an error, a body that is not an object, a name that is not a non-empty
 * string, engines that is not an array), `ended` when it answered 401, the
 * session being gone, or 403, the manager refusing its user, `revoked` of the
 * second (the page says which: fe/briefs/09-signin-only.md, S1b.1). The page
 * decides what either means: the shell's read shows the fallback words and
 * signs nobody out (13 N.5).
 */
export async function readNode(): Promise<{
  node: NodeInfo | null
  ended: boolean
  revoked: boolean
}> {
  try {
    const reply = await call('/api/node')
    const revoked = sessionRevoked(reply)
    if (sessionEnded(reply) || revoked)
      return { node: null, ended: true, revoked }
    if (!reply.ok || !isRecord(reply.body))
      return { node: null, ended: false, revoked: false }
    const name = reply.body.name
    const engines = enginesIn(reply.body.engines)
    // A name with nothing in it, spaces included, is no name: the shell keeps
    // its fallback words (13 N.5).
    if (typeof name !== 'string' || name.trim() === '' || engines === null)
      return { node: null, ended: false, revoked: false }
    return {
      node: {
        name,
        version: versionIn(reply.body.version),
        engines,
        os: osIn(reply.body.os),
        vulkan: vulkanIn(reply.body.vulkan),
        gpus: gpusIn(reply.body.gpus),
        nodeInfoKey: nodeInfoKeyIn(reply.body.nodeInfo),
      },
      ended: false,
      revoked: false,
    }
  } catch {
    return { node: null, ended: false, revoked: false }
  }
}

/** One card of a metrics sample (fe/briefs/70-node-metrics.md, MT.1): its PCI
 * address, the reading when both its figures are of one, and the reason there
 * is none. */
export type NodeMetricsCard = {
  pci: string
  reading: NodeGpuMemory | null
  reason: string | null
  /** The GPU's use in per mille (brief 130 NC130.17). */
  busy: NodeSensor
  tempC: NodeSensor
  vramTempC: NodeSensor
}

/** One sensor's answer: the value, or null and the reason there is none. */
export type NodeSensor = { value: number | null; reason: string | null }

/** One metrics sample, what GET /api/node/metrics answers before its first
 * sentence: `readAt` the moment of the sample or `null` before the first one,
 * the cards in bus order, the system memory and the CPU load, each a reading
 * or `null` with its reason (MT.1). */
export type NodeMetricsSample = {
  readAt: string | null
  gpus: NodeMetricsCard[]
  ram: NodeGpuMemory | null
  ramReason: string | null
  cpu: number | null
  cpuReason: string | null
  cpuTempC: NodeSensor
  ramTempC: NodeSensor
}

/** What GET /api/node/metrics answered (MT.1): the sample, `unavailable` for
 * the 503 of an observer that did not answer, `failed` for any other failure,
 * and the session's two answers. */
export type NodeMetricsRead =
  | { kind: 'ok'; sample: NodeMetricsSample }
  | { kind: 'unavailable' }
  | { kind: 'failed' }
  | { kind: 'ended' }
  | { kind: 'revoked' }

/** A sensor's two fields: a value out of `valid` is a failed read, and no
 * value with no reason has not been measured yet (NC130.19). */
function sensorIn(
  value: unknown,
  reason: unknown,
  valid: (v: number) => boolean,
  failed: string,
): NodeSensor {
  if (typeof value === 'number' && Number.isFinite(value) && valid(value))
    return { value, reason: null }
  return {
    value: null,
    reason: value != null ? failed : (textIn(reason) ?? 'sensor-pending'),
  }
}

function temperatureIn(value: unknown, reason: unknown): NodeSensor {
  return sensorIn(value, reason, () => true, 'temperature-read-failed')
}

/** One card of a sample: the item with a text PCI address, its reading only
 * when both its figures are of one, its reason; null for an item that is not
 * an object or has no text PCI address (MT.1). */
function cardIn(value: unknown): NodeMetricsCard | null {
  if (!isRecord(value)) return null
  const pci = textIn(value.pci)
  if (pci === null) return null
  return {
    pci,
    reading: memoryIn(value),
    reason: textIn(value.reason),
    busy: sensorIn(
      value.busyPermille,
      value.busyReason,
      (v) => v >= 0 && v <= 1000,
      'busy-read-failed',
    ),
    tempC: temperatureIn(value.tempC, value.tempReason),
    vramTempC: temperatureIn(value.vramTempC, value.vramTempReason),
  }
}

/** The cards of a sample, in the reply's order, the items without a text PCI
 * address left out; the empty one for no list (MT.1). */
function cardsIn(value: unknown): NodeMetricsCard[] {
  if (!Array.isArray(value)) return []
  const cards: NodeMetricsCard[] = []
  for (const item of value) {
    const card = cardIn(item)
    if (card !== null) cards.push(card)
  }
  return cards
}

/** The CPU load: `busyPermille` when it is a finite number in 0..1000, null
 * for anything else (MT.1). */
function busyIn(value: unknown): number | null {
  if (!isRecord(value)) return null
  const permille = value.busyPermille
  return typeof permille === 'number' &&
    Number.isFinite(permille) &&
    permille >= 0 &&
    permille <= 1000
    ? permille
    : null
}

/** The sample of the reply's body (MT.1). */
function sampleIn(body: Record<string, unknown>): NodeMetricsSample {
  return {
    readAt: textIn(body.readAt),
    gpus: cardsIn(body.gpus),
    ram: memoryIn(body.ram),
    ramReason: textIn(body.ramReason),
    cpu: busyIn(body.cpu),
    cpuReason: textIn(body.cpuReason),
    cpuTempC: temperatureIn(body.cpuTempC, body.cpuTempReason),
    ramTempC: temperatureIn(body.ramTempC, body.ramTempReason),
  }
}

/**
 * The node's live figures (fe/briefs/70-node-metrics.md, MT.1):
 * `GET /api/node/metrics`, the observer's latest sample. `ended` and `revoked`
 * are the session's two answers (401, 403 `session-not-administrator`);
 * `unavailable` is the 503 `metrics-unavailable` of an observer that did not
 * answer; `failed` is any other failure: another status or key, a body that is
 * no object, a network failure, the 15 s GET limit.
 */
export async function readMetrics(): Promise<NodeMetricsRead> {
  try {
    const reply = await call('/api/node/metrics')
    if (sessionEnded(reply)) return { kind: 'ended' }
    if (sessionRevoked(reply)) return { kind: 'revoked' }
    if (
      reply.status === 503 &&
      isRecord(reply.body) &&
      reply.body.key === 'metrics-unavailable'
    )
      return { kind: 'unavailable' }
    if (!reply.ok || !isRecord(reply.body)) return { kind: 'failed' }
    return { kind: 'ok', sample: sampleIn(reply.body) }
  } catch {
    return { kind: 'failed' }
  }
}

/** Whether the Usage section's GPU part is in probe mode (MT.2, MT.7): the
 * answer is `unavailable` or `failed`, or a sample with a `readAt` whose cards
 * carry no reading. A sample with `readAt` null sends no probe read. */
export function needsProbe(read: NodeMetricsRead): boolean {
  if (read.kind === 'ok')
    return (
      read.sample.readAt !== null &&
      !read.sample.gpus.some((card) => card.reading !== null)
    )
  return read.kind === 'unavailable' || read.kind === 'failed'
}

/** The five ranges the picker offers, in the order it shows them (MT.14). */
export const RANGES = ['1h', '4h', '24h', '7d', '30d'] as const

/** One of the five ranges (MT.14). */
export type HistoryRange = (typeof RANGES)[number]

/** The bucket width in seconds each range draws with (brief 70 section 0):
 * every range is one tier, so the checked range names it. */
export const STEP: Record<HistoryRange, number> = {
  '1h': 5,
  '4h': 20,
  '24h': 120,
  '7d': 900,
  '30d': 3600,
}

/** The picker's words for one range (MT.14). */
export function rangeLabel(range: HistoryRange | '1y'): string {
  switch (range) {
    case '1h':
      return t('node-history-range-1h')
    case '4h':
      return t('node-history-range-4h')
    case '24h':
      return t('node-history-range-24h')
    case '7d':
      return t('node-history-range-7d')
    case '30d':
      return t('node-history-range-30d')
    case '1y':
      return t('node-history-range-1y')
  }
}

/** One bucket of a history series (MT.1): `t` the bucket's start in epoch
 * seconds and the three figures in the series' unit, or `null` for a gap: no
 * sample in that bucket. */
export type NodeHistoryPoint = {
  t: number
  min: number
  avg: number
  max: number
} | null

/** One series of a history answer: its name (`cpu`, `ram` or `vram:<pci>`) and
 * its buckets, oldest first. */
export type NodeHistorySeries = { name: string; points: NodeHistoryPoint[] }

/** The history of one range (MT.1): the bucket width in seconds, the series,
 * in the reply's order, and the range the reply names: one of the five, null
 * when the reply names none of them. */
export type NodeHistory = {
  step: number
  series: NodeHistorySeries[]
  range: HistoryRange | null
}

/** What GET /api/node/metrics/history answered (MT.1): the history,
 * `unavailable` for the 503 of an observer that did not answer, `failed` for
 * any other failure, and the session's two answers. */
export type NodeHistoryRead =
  | { kind: 'ok'; history: NodeHistory }
  | { kind: 'unavailable' }
  | { kind: 'failed' }
  | { kind: 'ended' }
  | { kind: 'revoked' }

/** One bucket of the reply's body: the four finite numbers, or `null` for a
 * gap: a `null` item and anything else are a gap (MT.1). */
function pointIn(value: unknown): NodeHistoryPoint {
  if (!isRecord(value)) return null
  const { t, min, avg, max } = value
  const finite = (v: unknown): v is number =>
    typeof v === 'number' && Number.isFinite(v)
  if (!finite(t) || !finite(min) || !finite(avg) || !finite(max)) return null
  return { t, min, avg, max }
}

/** The series of the reply's body: the items with a text `name` and an array
 * `points`, in the reply's order; the rest are left out (MT.1). */
function seriesIn(value: unknown): NodeHistorySeries[] {
  if (!Array.isArray(value)) return []
  const series: NodeHistorySeries[] = []
  for (const item of value) {
    if (!isRecord(item)) continue
    const name = textIn(item.name)
    if (name === null || !Array.isArray(item.points)) continue
    series.push({ name, points: item.points.map(pointIn) })
  }
  return series
}

/** The range the reply names: one of the picker's five, null for anything
 * else, so a body that names no range of the five carries none. */
function rangeIn(value: unknown): HistoryRange | null {
  return value === '1h' ||
    value === '4h' ||
    value === '24h' ||
    value === '7d' ||
    value === '30d'
    ? value
    : null
}

/**
 * The metrics history of one range (fe/briefs/70-node-metrics.md, MT.1):
 * `GET /api/node/metrics/history?range=<range>`, with `series` for one series
 * alone and `poll` for a read a timer makes, which renews no session. `ended` and `revoked` are the
 * session's two answers (401, 403 `session-not-administrator`); `unavailable`
 * is the 503 `metrics-unavailable` of an observer that did not answer; `failed`
 * is any other failure: another status or key (the 400 `metrics-bad-range`
 * included), a body without a positive `step` or an array `series`, a network
 * failure, the 15 s GET limit. The history carries the range the reply names
 * when it is one of the five, null when the reply names none of them.
 */
export async function readHistory(
  range: string,
  one?: string,
  poll = false,
): Promise<NodeHistoryRead> {
  try {
    const reply = await call(
      `/api/node/metrics/history?range=${encodeURIComponent(range)}` +
        (one === undefined ? '' : `&series=${encodeURIComponent(one)}`) +
        (poll ? '&poll=1' : ''),
    )
    if (sessionEnded(reply)) return { kind: 'ended' }
    if (sessionRevoked(reply)) return { kind: 'revoked' }
    if (
      reply.status === 503 &&
      isRecord(reply.body) &&
      reply.body.key === 'metrics-unavailable'
    )
      return { kind: 'unavailable' }
    if (!reply.ok || !isRecord(reply.body)) return { kind: 'failed' }
    const { step, series } = reply.body
    if (
      typeof step !== 'number' ||
      !Number.isFinite(step) ||
      step <= 0 ||
      !Array.isArray(series)
    )
      return { kind: 'failed' }
    return {
      kind: 'ok',
      history: {
        step,
        series: seriesIn(series),
        range: rangeIn(reply.body.range),
      },
    }
  } catch {
    return { kind: 'failed' }
  }
}

/** The Gateway row's data (fe/briefs/64-small-leftovers.md, 64 LO.2 to LO.4):
 * the installed gateway with its state, the not-installed answer, or `null` for
 * a read that answered nothing of that shape. */
export type GatewayRead =
  { installed: true; state: string } | { installed: false } | null

/**
 * The gateway's state for the node page's Gateway row, from GET
 * /api/gateway/enabled: `{installed: true, state}` when the read answered 200
 * with a boolean `installed` true and a string `state`, `{installed: false}`
 * when it answered 200 with `installed` false, and `null` for any other answer
 * (a status other than 200, a body without a boolean `installed` or, when
 * installed, without a string `state`, a body that is not JSON, no answer, the
 * time limit). A 401 or 403 is no session answer here: the page's GET /api/node
 * read alone owns the session's answers (64 decision 4).
 */
export async function readGateway(): Promise<GatewayRead> {
  try {
    const reply = await call('/api/gateway/enabled')
    if (reply.status !== 200 || !isRecord(reply.body)) return null
    if (reply.body.installed === false) return { installed: false }
    if (reply.body.installed !== true) return null
    return typeof reply.body.state === 'string'
      ? { installed: true, state: reply.body.state }
      : null
  } catch {
    return null
  }
}
