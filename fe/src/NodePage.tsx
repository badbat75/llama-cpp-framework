// The node page (#/node, fe/briefs/18-about-node-info.md, 18 AN.5, AN.8,
// AN.9, AN.10 to AN.14, fe/briefs/64-small-leftovers.md section A,
// fe/briefs/70-node-metrics.md part A, MT.1 to MT.13, and
// fe/briefs/79-node-gpu-memory.md, NM.1 to NM.11): what is installed on this
// host, read from GET /api/node at every arrival, since an engine upgrade does
// not restart the web service, and from GET /api/gateway/enabled beside it for
// the Gateway row (64 LO.1). The read asks the manager, which may spawn its
// Vulkan child, so the skeleton (17a.4) is seen. The System section and the
// GPUs blocks show the live tiles (fe/briefs/130-node-live-charts.md, slice B,
// NC130.14 to .28): the figures from GET /api/node/metrics and the 5 minutes of
// GET /api/node/metrics/history, read together every 5 s while the tab is
// visible and the Live updates switch is on.
import {
  Fragment,
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
} from 'react'
import { readGpuProbe, type GpuProbe } from './GpuSplit.tsx'
import {
  needsProbe,
  readGateway,
  readHistory,
  readMetrics,
  readNode,
  type GatewayRead,
  type NodeBackend,
  type NodeGpu,
  type NodeGpuVulkan,
  type NodeInfo,
  type NodeMetricsRead,
  type NodeMetricsSample,
  type NodeOs,
  type NodeVulkan,
} from './node.ts'
import HfAccount from './HfAccount.tsx'
import {
  CardTiles,
  SystemTiles,
  hasMemoryTile,
  type Charts,
} from './NodeTiles.tsx'
import PageCopy from './PageCopy.tsx'
import PageHeading from './PageHeading.tsx'
import type { Instance, InstancesStore } from './Instances.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { Lines, Loading } from './Skeleton.tsx'
import {
  LiveRow,
  NO_SPEEDS,
  SpeedsSection,
  fetchSpeeds,
  nextSpeeds,
} from './Speeds.tsx'
import type { SignedOut } from './session.ts'
import { StateShape, stateLabel } from './StateBadge.tsx'
import { StaleLine, useStaleState } from './StaleState.tsx'
import { t } from './strings.ts'
import { joined, Value } from './Value.tsx'

/** How often the page reads the metrics and the charts while the tab is visible and
 * the switch is on (MT.11), counted from the previous answer. */
const POLL_MS = 5_000

/** A backend package's display name, by its suffix (13 N.8). A suffix the
 * strings do not know is shown as it was sent: it is data. */
function backendName(suffix: string): string {
  switch (suffix) {
    case 'cuda':
      return t('backend-cuda')
    case 'rocm':
      return t('backend-rocm')
    case 'vulkan':
      return t('backend-vulkan')
    default:
      return suffix
  }
}

/** One installed engine: its heading, its version, its backend packages. */
function Engine({
  engine,
  version,
  backends,
}: {
  engine: string
  version: string | null
  backends: NodeBackend[]
}) {
  return (
    // Each engine's rows are siblings of its heading, so the terms and values
    // stay the direct children of the list (H40).
    <Fragment>
      <h3>{engine}</h3>
      <dl className="assets">
        <dt>{t('about-version')}</dt>
        <Value value={version} />
        {backends.length === 0 && (
          <Fragment>
            <dt>{t('about-backends')}</dt>
            <dd className="muted">{t('about-backends-none')}</dd>
          </Fragment>
        )}
        {backends.map((backend, i) => (
          <Fragment key={i}>
            <dt>{backendName(backend.name)}</dt>
            <Value value={backend.version} />
          </Fragment>
        ))}
      </dl>
    </Fragment>
  )
}

/** The operating system value: its name and its version, in that order, joined
 * by one space, or the one that is there (18 decision 5). */
function osValue(os: NodeOs | null): string | null {
  return os === null ? null : joined([os.name, os.version])
}

/** The vendor of a GPU (18 AN.10, decision 6): the name the fe gives the id, in
 * the body font. An id it does not name is data, shown as sent in mono, and
 * null is the muted word. */
function Vendor({ vendor }: { vendor: string | null }) {
  switch (vendor) {
    case '1002':
      return <dd>{t('vendor-amd')}</dd>
    case '10de':
      return <dd>{t('vendor-nvidia')}</dd>
    case '8086':
      return <dd>{t('vendor-intel')}</dd>
    default:
      return <Value value={vendor} />
  }
}

/** The driver row (18 AN.11): the driver and its module version, joined. No
 * module version means the driver is part of the kernel, so its version is the
 * kernel's, said in its own words; no driver is the muted word. */
function Driver({
  driver,
  version,
}: {
  driver: string | null
  version: string | null
}) {
  if (driver === null) return <dd className="muted">{t('node-driver-none')}</dd>
  if (version === null)
    // The two parts are inline spans so the words sit in the same line of the
    // value, and the dd carries neither class: the name is data, the words are
    // not.
    return (
      <dd>
        <span className="mono">{driver}</span>{' '}
        <span className="muted">{t('node-driver-in-kernel')}</span>
      </dd>
    )
  return <dd className="mono">{joined([driver, version])}</dd>
}

/** The word for a device Vulkan has nothing for (18 AN.12), by what the node's
 * device list answered: a device the list did not reach, no Vulkan driver, and
 * the rest, the read including an answer that is none of the three words. */
function vulkanWord(vulkan: NodeVulkan | null): string {
  switch (vulkan) {
    case 'ok':
      return t('node-vulkan-not-seen')
    case 'none':
      return t('node-vulkan-none')
    default:
      return t('node-vulkan-failed')
  }
}

/** The Vulkan row (18 AN.12): what the device list reports for this GPU, the
 * driver and the info joined; a device it reports nothing for, and a device it
 * has no row for, are the muted words. */
function Vulkan({
  row,
  node,
}: {
  row: NodeGpuVulkan | null
  node: NodeVulkan | null
}) {
  if (row !== null) {
    const value = joined([row.driver, row.info])
    return value === null ? (
      <dd className="muted">{t('node-vulkan-unreported')}</dd>
    ) : (
      <dd className="mono">{value}</dd>
    )
  }
  return <dd className="muted">{vulkanWord(node)}</dd>
}

/** One GPU: its heading, its tiles, and the four facts the page always shows,
 * each a word when the reply has none (18 AN.10 to AN.12). A card whose driver
 * reports no memory keeps that word in the list's Memory row (130 NC130.19). */
function Gpu({
  gpu,
  index,
  vulkan,
  sample,
  charts,
}: {
  gpu: NodeGpu
  /** The row's place in the reply, from 0. */
  index: number
  /** What the node's Vulkan device list answered. */
  vulkan: NodeVulkan | null
  /** The live sample, null when the page shows none. */
  sample: NodeMetricsSample | null
  charts: Charts
}) {
  // The heading is numbered from 1 in the reply's order, so two cards of the
  // same model read apart in a screen reader's heading list (WCAG 2.4.6).
  const number = String(index + 1)
  const card = sample?.gpus.find((c) => c.pci === gpu.pci)
  return (
    // The rows are siblings of the heading, as the engine's (H40).
    <Fragment>
      <h3>
        {gpu.name === null
          ? t('node-gpu-title-unnamed', number)
          : t('node-gpu-title', number, gpu.name)}
      </h3>
      {sample !== null && card !== undefined && (
        <CardTiles
          card={card}
          name={t('node-gpu-title-unnamed', number)}
          sample={sample}
          charts={charts}
        />
      )}
      <dl className="assets">
        {sample !== null &&
          card !== undefined &&
          hasMemoryTile(sample) &&
          card.reading === null &&
          card.reason === 'memory-no-source' && (
            <Fragment>
              <dt>{t('node-gpu-memory-label')}</dt>
              <dd className="muted">{t('node-gpu-memory-no-source')}</dd>
            </Fragment>
          )}
        <dt>{t('node-gpu-vendor')}</dt>
        <Vendor vendor={gpu.vendor} />
        <dt>{t('node-gpu-pci')}</dt>
        <Value value={gpu.pci} />
        <dt>{t('node-gpu-driver')}</dt>
        <Driver driver={gpu.driver} version={gpu.version} />
        <dt>{t('node-gpu-vulkan')}</dt>
        <Vulkan row={gpu.vulkan} node={vulkan} />
      </dl>
    </Fragment>
  )
}

/** Under the GPUs heading (18 AN.13): one block per row, the word for a node
 * with none, and the words for the manager's facts that did not arrive. A
 * paragraph, never an alert: nobody acted. A card of the sample that no row
 * has is a block after them, named by its PCI address (130 NC130.16). */
function GpuSection({
  node,
  view,
  charts,
}: {
  node: NodeInfo
  view: MetricsView
  charts: Charts
}) {
  const sample = view.kind === 'live' ? view.sample : null
  const loose =
    sample?.gpus.filter(
      (card) => !node.gpus?.some((gpu) => gpu.pci === card.pci),
    ) ?? []
  return (
    <>
      {node.gpus === null ? (
        <p>
          {node.nodeInfoKey === 'client-unavailable'
            ? t('node-info-unavailable')
            : t('node-info-failed')}
        </p>
      ) : node.gpus.length === 0 ? (
        <p>{t('node-gpus-none')}</p>
      ) : (
        node.gpus.map((gpu, i) => (
          <Gpu
            key={i}
            gpu={gpu}
            index={i}
            vulkan={node.vulkan}
            sample={sample}
            charts={charts}
          />
        ))
      )}
      {sample !== null &&
        loose.map((card) => (
          <Fragment key={card.pci}>
            <h3>{t('node-usage-gpu-pci', card.pci)}</h3>
            <CardTiles
              card={card}
              name={t('node-usage-gpu-pci', card.pci)}
              sample={sample}
              charts={charts}
            />
          </Fragment>
        ))}
    </>
  )
}

/** A moment as the page writes it: local time, to the minute. */
function shown(moment: Date): string {
  return moment.toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
}

/** A sentence that holds a moment as a `time` element, the moment as sent in
 * its `datetime`: the text is split on its one placeholder. */
function WithTime({
  text,
  iso,
  at,
}: {
  text: string
  iso: string
  at: string
}) {
  const [before, after] = text.split('{0}')
  return (
    <>
      {before}
      <time dateTime={iso}>{at}</time>
      {after}
    </>
  )
}

/** One row of the probe's memory (23 A5.1): the card's id and name, the used
 * and total MiB in the used words (79 NM.6), and a meter of the used part
 * named by that label, carrying the text as its value. */
function MemoryRow({
  id,
  name,
  freeMib: free,
  totalMib: total,
}: GpuProbe['devices'][number]) {
  const labelId = useId()
  const label = name === null ? id : t('node-gpu-memory-device', id, name)
  if (free === null || total === null)
    return (
      <div className="memory-row">
        <p>{label}</p>
      </div>
    )
  const used = Math.min(total, Math.max(0, total - free))
  const text = t('node-memory-used', String(used), String(total))
  return (
    <div className="memory-row">
      <p id={labelId}>{label}</p>
      <p>{text}</p>
      <div
        role="meter"
        aria-labelledby={labelId}
        aria-valuemin={0}
        aria-valuemax={total}
        aria-valuenow={used}
        aria-valuetext={text}
      >
        <span style={{ width: `${total === 0 ? 0 : (used / total) * 100}%` }} />
      </div>
    </div>
  )
}

/** The Usage section's state (MT.3 to MT.10): the sentence of the observer that
 * has not sampled yet, the live figures, or the one sentence of an unavailable
 * or a failed answer. */
type MetricsView =
  | { kind: 'no-sample' }
  | { kind: 'live'; sample: NodeMetricsSample }
  | { kind: 'unavailable' }
  | { kind: 'failed' }

/** The state of the engine's probe read (MT.7): none, no read sent yet or the
 * GPU part turned live and back; reading; done, the page holds a probe; or
 * failed, the read answered nothing and the page holds none. */
type ProbeState = 'none' | 'reading' | 'done' | 'failed'

/** The probe read's skeleton lines (MT.7): the three lines 300 ms in, as the
 * page's skeleton waits (17a.3). The status line is the Usage section's own
 * and never this one's (M6Af), so the lines come and go with the read while
 * the region stays the same element. */
function ProbeLoading() {
  const [slow, setSlow] = useState(false)
  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), 300)
    return () => clearTimeout(timer)
  }, [])
  return slow ? <Lines n={3} /> : null
}

/** The engine's probe's part (MT.7, MT.9, MT.10): the probe line with the
 * moment it ran, the rows, the none sentence for an empty probe, the loading
 * state while its read runs with no probe held, and the page's failure with
 * Read again for a probe read that answered nothing. `readFailed` puts a
 * sentence before the part (MT.7): with a probe moment it is the one sentence
 * of 79 NM.7, the failed live read and the probe figures in one, in place of
 * the probe line; without one the live-failed sentence stands alone. The
 * status line is the Usage section's, not this part's (M6Af): the section holds
 * it from its first render, so the region never remounts with the read. */
function ProbePart({
  readFailed,
  probe,
  probeState,
  onRead,
}: {
  readFailed: boolean
  probe: GpuProbe | null
  probeState: ProbeState
  onRead: () => Promise<void>
}) {
  const reading = probeState === 'reading' && probe === null
  // The probe moment when there is one to show: sent, and a parseable date.
  const at =
    probe !== null &&
    probe.probedAt !== null &&
    !Number.isNaN(Date.parse(probe.probedAt))
      ? probe.probedAt
      : null
  const combined = readFailed && at !== null
  return (
    <>
      {readFailed &&
        (at !== null ? (
          <p>
            <WithTime
              text={t('node-gpu-memory-probed-read-failed')}
              iso={at}
              at={shown(new Date(at))}
            />
          </p>
        ) : (
          <p>{t('node-gpu-memory-live-failed')}</p>
        ))}
      {reading ? (
        <ProbeLoading />
      ) : probe === null ? (
        // Only the failed state says the page failed: none holds nothing yet.
        probeState === 'failed' && (
          <>
            <p>{t('node-failed')}</p>
            <ReadAgain onRead={onRead} />
          </>
        )
      ) : (
        <>
          {!combined && at !== null && (
            <p>
              <WithTime
                text={t('node-gpu-memory-probed')}
                iso={at}
                at={shown(new Date(at))}
              />
            </p>
          )}
          {probe.devices.length === 0 ? (
            <p>{t('node-gpu-memory-none')}</p>
          ) : (
            probe.devices.map((row) => <MemoryRow key={row.id} {...row} />)
          )}
        </>
      )}
    </>
  )
}

/** The probe's part of the System section (MT.6, MT.7): shown in live mode
 * only while no card has a reading. */
function UsageGpus({
  sample,
  probe,
  probeState,
  onRead,
}: {
  sample: NodeMetricsSample
  probe: GpuProbe | null
  probeState: ProbeState
  onRead: () => Promise<void>
}) {
  if (hasMemoryTile(sample)) return null
  return (
    <ProbePart
      readFailed={sample.gpus.some(
        (card) => card.reason === 'memory-read-failed',
      )}
      probe={probe}
      probeState={probeState}
      onRead={onRead}
    />
  )
}

/** The Usage section (MT.3): the h2, then the state's own words. Live: the
 * Stale state line, the charts' note, the CPU and RAM tiles and the probe's part. No sample yet: one sentence.
 * Unavailable or failed: the sentence and the probe's rows. The section is
 * also the probe's live region's home (M6Af): the region is one keyed element
 * the section holds from its first render, in the DOM and empty before the
 * probe read is sent, carrying the loading text only while the read runs, so
 * it stays the same element through the read, a failure and a Read again. The
 * section is left out when the node reply is a failure (18 AN.9: the failure
 * words take the page then), and holds the heading and the empty, exposed
 * region alone while the reads are open (MT.2, M6Af). */
function Usage({
  view,
  node,
  charts,
  chartsFailed,
  probe,
  probeState,
  stale,
  onRead,
}: {
  /** The metrics view, undefined while the reads are open (MT.2): the heading
   * and the empty, exposed region only. */
  view: MetricsView | undefined
  /** The node reply: undefined while its read is open, null when it failed
   * (the section is left out then). */
  node: NodeInfo | null | undefined
  charts: Charts
  /** The charts' latest read failed (NC130.25). */
  chartsFailed: boolean
  probe: GpuProbe | null
  probeState: ProbeState
  stale: Date | null
  onRead: () => Promise<void>
}) {
  if (node === null) return null
  // The reads are open (MT.2): the heading and the region, and nothing else.
  // The region is exposed and empty here, not hidden: a live region must be
  // present and exposed before its text changes (MDN, ARIA live regions), so
  // it sits here from the first render and carries the probe's text once the
  // content is up; the page's own loading status (18 AN.9) stays the only
  // role="status" with text while the skeleton shows.
  if (node === undefined || view === undefined)
    return (
      <section>
        <h2>{t('node-usage-title')}</h2>
        <p role="status" key="probe-status" />
      </section>
    )
  const reading = probeState === 'reading' && probe === null
  return (
    <section>
      <h2>{t('node-usage-title')}</h2>
      {view.kind === 'no-sample' ? (
        <p>{t('node-usage-no-sample')}</p>
      ) : view.kind === 'unavailable' || view.kind === 'failed' ? (
        <>
          <p>
            {view.kind === 'unavailable'
              ? t('node-usage-unavailable')
              : t('node-usage-failed')}
          </p>
          <ProbePart
            readFailed={false}
            probe={probe}
            probeState={probeState}
            onRead={onRead}
          />
        </>
      ) : (
        <>
          <StaleLine since={stale} />
          <p className="muted" data-copy="skip">
            {chartsFailed ? t('node-charts-failed') : t('node-charts-note')}
          </p>
          <SystemTiles sample={view.sample} charts={charts} />
          <UsageGpus
            sample={view.sample}
            probe={probe}
            probeState={probeState}
            onRead={onRead}
          />
        </>
      )}
      {/* M6Af: the live region, the section's last element in every view that
          reads the probe, keyed so it is the one element from the skeleton on:
          some screen readers do not announce text a live region carries when
          it mounts (MDN, ARIA live regions: have the region in the markup
          before its content changes). The no-sample view reads no probe and
          holds no region (MT.8). */}
      {view.kind !== 'no-sample' && (
        <p role="status" key="probe-status">
          {reading ? t('node-usage-probe-loading') : null}
        </p>
      )}
    </section>
  )
}

export default function NodePage({
  store,
  onSignedOut,
  host,
}: {
  /** The app's one read of the instances, for the speeds' rows. */
  store: InstancesStore
  /** Raised when the read answers 401, the session being gone, or 403, the
   * manager refusing its user (18 AN.9, 09 S1b.1). */
  onSignedOut: (reason: SignedOut) => void
  /** The host's name the shell read (brief 34, NL.6), the heading's words;
   * null while that read is open or after it failed. */
  host: string | null
}) {
  // undefined while the read is open, null when it has nothing to show.
  const [node, setNode] = useState<NodeInfo | null | undefined>(undefined)
  // The Gateway row (64 LO.1): undefined while its read is open, the row when
  // it answered, null when the read failed; a Read again whose gateway read
  // failed keeps the row the page last showed (64 LO.4).
  const [gateway, setGateway] = useState<GatewayRead | undefined>(undefined)
  // The Usage section's view (MT.2): undefined while the first metrics answer
  // is open, the skeleton holding for it.
  const [metrics, setMetrics] = useState<MetricsView | undefined>(undefined)
  // The kind of the view the page last showed (MT.9): the poll's callbacks
  // read it from the ref, and an unavailable view starts no poll.
  const viewKind = useRef<MetricsView['kind'] | null>(null)
  // The tiles' 5 minutes (NC130.20): the last good answer, and whether the
  // latest one failed (NC130.25). The number orders the reads.
  const [charts, setCharts] = useState<Charts>({ series: [], step: 5 })
  const [chartsFailed, setChartsFailed] = useState(false)
  const chartsSeq = useRef(0)
  // The probe of the engine's devices, null when its read answered nothing
  // (23 A5.1), and the moment both reads were made (23 A10.1).
  const [probe, setProbe] = useState<GpuProbe | null>(null)
  const [readAt, setReadAt] = useState(() => new Date())
  const [said, setSaid] = useState('')
  // Counts the page's Read again: the Hugging Face section reads its account
  // again at each change (33 E1.5).
  const [rereads, setRereads] = useState(0)
  // The Live updates switch (MT.12): On at every arrival, not remembered.
  const [liveOn, setLiveOn] = useState(true)

  // The page is there: a read that lands after it left touches nothing, and
  // raises no sign-out (the dead page's 401 is nobody's).
  const mounted = useRef(true)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  // A read runs: the page's Read again sends no second one.
  const reading = useRef(false)
  // Orders the page's reads: each takes the counter's number before its
  // /api/node request and keeps it, and an answer whose number the counter
  // has moved past is a late one, dropped.
  const readSeq = useRef(0)
  // Orders the probe reads the same way: an answer whose number the counter
  // has moved past is an older one, dropped, so an older probe never lands
  // over a newer one's answer.
  const probeSeq = useRef(0)
  const [busy, setBusy] = useState(false)

  // The poll (MT.11): one timer, rescheduled after each answer, sending the
  // metrics read alone while the tab is visible and the switch is on.
  const pollTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  // The read the poll timer sends: set by an effect, the read is defined later.
  const pollRead = useRef<() => void>(() => undefined)
  // The reads running, the page's own or the poll's, counted: the poll starts
  // no read while one runs (MT.11), so a Read again and a poll never overlap,
  // however one ends against the other.
  const readsInFlight = useRef(0)
  const liveOnRef = useRef(true)
  // The last probe the page holds, and the state of the probe read: none, no
  // read sent yet or the GPU part turned live and back (MT.7), reading, done
  // (the page holds one) or failed. The poll reads the probe only from none
  // (MT.7); Read again reads it from any state. It is state, not a ref, so
  // the GPU part renders the loading line and the failure from it.
  const probeRef = useRef<GpuProbe | null>(null)
  const [probeState, setProbeState] = useState<ProbeState>('none')
  const { stale, good, failed } = useStaleState()
  // The speeds (138 PL2), read with each read of the metrics, and the app's
  // list, which names their instances and says which run.
  const [speeds, setSpeeds] = useState(NO_SPEEDS)
  const speedsSeq = useRef(0)
  const [instances, setInstances] = useState<Instance[]>([])
  useEffect(
    () =>
      store.watch((a) => {
        if (Array.isArray(a)) setInstances(a)
      }),
    [store],
  )

  /** The probe read (MT.2, MT.7): started once the page's reads have answered,
   * never awaited by the page's render; its answer fills the GPU rows when it
   * lands, unless a newer probe read has started in the meantime, so a hung
   * probe's late answer still lands when no newer read superseded it. A reread
   * (`again`) whose probe answers nothing keeps the probe the page last showed
   * (23 A5.1). The state moves with the read: reading while it runs, then done
   * or failed by what the read leaves the page holding. */
  const readProbe = useCallback((again: boolean) => {
    const seq = ++probeSeq.current
    setProbeState('reading')
    void readGpuProbe().then((devices) => {
      if (!mounted.current || probeSeq.current !== seq) return
      probeRef.current = again && devices === null ? probeRef.current : devices
      setProbeState(probeRef.current === null ? 'failed' : 'done')
      setProbe(probeRef.current)
    })
  }, [])

  const stopPolls = useCallback(() => {
    if (pollTimer.current !== null) clearTimeout(pollTimer.current)
    pollTimer.current = null
  }, [])

  useEffect(() => stopPolls, [stopPolls])

  /** Shows a Usage view and remembers its kind: the poll's callbacks read the
   * kind from the ref, and an unavailable view starts no poll (MT.9). */
  const showMetrics = useCallback((view: MetricsView) => {
    viewKind.current = view.kind
    setMetrics(view)
  }, [])

  /** Whether the poll may start a read now (MT.11, MT.12): the page is there,
   * the switch is on, the tab is visible, no read runs, and the view is not
   * the unavailable one (MT.9). */
  const pollable = useCallback(
    () =>
      mounted.current &&
      liveOnRef.current &&
      document.visibilityState === 'visible' &&
      readsInFlight.current === 0 &&
      viewKind.current !== 'unavailable',
    [],
  )

  /** The next read 5 s from now (MT.11), only while the switch is on and the
   * tab is visible and the view is not the unavailable one (MT.9); a read in
   * flight reads again itself when it ends, and a tick that finds one running
   * sends nothing and re-arms. */
  const schedulePoll = useCallback(() => {
    stopPolls()
    if (
      !liveOnRef.current ||
      document.visibilityState !== 'visible' ||
      viewKind.current === 'unavailable'
    )
      return
    const arm = () => {
      pollTimer.current = setTimeout(() => {
        pollTimer.current = null
        if (readsInFlight.current === 0) pollRead.current()
        else arm()
      }, POLL_MS)
    }
    arm()
  }, [stopPolls])

  /** The charts' read (NC130.21), counted among the reads in flight. A
   * timer's read by its query, it renews no session. A failed one keeps the
   * last drawing; an answer a newer read passed is dropped. */
  const readCharts = useCallback(async () => {
    const n = ++chartsSeq.current
    readsInFlight.current += 1
    const res = await readHistory('5m', undefined, true)
    readsInFlight.current -= 1
    if (!mounted.current || chartsSeq.current !== n) return
    if (res.kind === 'ended' || res.kind === 'revoked') onSignedOut(res.kind)
    else {
      if (res.kind === 'ok') setCharts(res.history)
      setChartsFailed(res.kind !== 'ok')
    }
  }, [onSignedOut])

  /** The speeds' read and the list's (SP138.8), counted as the charts'. */
  const readSpeeds = useCallback(async () => {
    const n = ++speedsSeq.current
    readsInFlight.current += 1
    const [got] = await Promise.all([fetchSpeeds(), store.read()])
    readsInFlight.current -= 1
    if (!mounted.current || speedsSeq.current !== n) return
    if (got.kind === 'ended' || got.kind === 'revoked') onSignedOut(got.kind)
    else setSpeeds((now) => nextSpeeds(now, got))
  }, [onSignedOut, store])

  /** The poll's read (MT.11, NC130.21): the metrics, the charts and the speeds, started
   * only when no read runs, so a Read again and a poll never overlap. A good sample replaces the
   * figures and the Updated line; a failed answer keeps them and ages the
   * Stale state line; the session's two answers sign out. The probe is read
   * only from the state none when the sample needs it (MT.7), and a sample
   * that leaves the GPU part live resets the state to none, so the turn back
   * to probe mode reads the probe once. An answer captured before a newer
   * Read again began is dropped. */
  const poll = async () => {
    if (readsInFlight.current > 0 || !mounted.current) return
    const seq = readSeq.current
    const charted = Promise.all([readCharts(), readSpeeds()])
    readsInFlight.current += 1
    let m: NodeMetricsRead
    try {
      m = await readMetrics()
    } finally {
      readsInFlight.current -= 1
    }
    if (!mounted.current || readSeq.current !== seq) return
    if (m.kind === 'ended') {
      onSignedOut('ended')
      return
    }
    if (m.kind === 'revoked') {
      onSignedOut('revoked')
      return
    }
    if (m.kind === 'ok') {
      good()
      if (m.sample.readAt === null) showMetrics({ kind: 'no-sample' })
      else showMetrics({ kind: 'live', sample: m.sample })
      if (needsProbe(m)) {
        if (probeState === 'none') readProbe(false)
      } else {
        setProbeState('none')
      }
    } else {
      // MT.9, MT.10: the figures stay on screen; only the line ages.
      failed()
    }
    await charted
    if (mounted.current && readSeq.current === seq) schedulePoll()
  }

  useEffect(() => {
    pollRead.current = () => {
      void poll()
    }
  })

  /** The page's reads (MT.2, MT.13): the node, the gateway, the metrics and
   * the charts go out together, before any answers; the node, the gateway and
   * the metrics are set as they answer and the probe is read only after them,
   * only when the GPU part needs it, its answer filling the GPU rows when it
   * lands. A reread that fails keeps what the page last showed; the Date when
   * it brought a new node and the page took it, with the moment it says. */
  const read = useCallback(
    async (again: boolean): Promise<Date | null> => {
      const seq = ++readSeq.current
      readsInFlight.current += 1
      try {
        const gw = readGateway()
        const m = readMetrics()
        // NC130.21: the charts go out with them and nothing waits for them;
        // the next poll is armed once both have answered.
        const charted = Promise.all([readCharts(), readSpeeds()])
        const arm = () =>
          void charted.then(() => {
            if (mounted.current && readSeq.current === seq) schedulePoll()
          })
        const r = readNode()
        const km = await m
        if (!mounted.current || readSeq.current !== seq) return null
        if (km.kind === 'ended') {
          onSignedOut('ended')
          return null
        }
        if (km.kind === 'revoked') {
          onSignedOut('revoked')
          return null
        }
        const r2 = await r
        if (!mounted.current || readSeq.current !== seq) return null
        if (r2.ended) {
          onSignedOut(r2.revoked ? 'revoked' : 'ended')
          return null
        }
        if (again && r2.node === null) {
          // 52.9, 24 A10.1: a reread that fails keeps the page; the poll
          // carries on from the metrics answer, unless the observer is
          // unavailable (MT.9: an unavailable answer starts no poll).
          if (km.kind !== 'unavailable') arm()
          return null
        }
        const now = new Date()
        if (km.kind === 'ok') {
          good()
          if (km.sample.readAt === null) showMetrics({ kind: 'no-sample' })
          else showMetrics({ kind: 'live', sample: km.sample })
        } else if (km.kind === 'unavailable') {
          showMetrics({ kind: 'unavailable' })
        } else {
          showMetrics({ kind: 'failed' })
        }
        setNode(r2.node)
        // MT.13: the next poll is 5 s from the metrics answer, not from the
        // gateway's, so a gateway that answers late does not hold it back;
        // MT.9: an unavailable answer starts no poll.
        if (km.kind !== 'unavailable') arm()
        const g = await gw
        if (!mounted.current || readSeq.current !== seq) return null
        setGateway((last) => (again && g === null ? last : g))
        setReadAt(now)
        // MT.2, MT.7: the probe is read now, only when the GPU part needs it,
        // and its answer is not awaited: the page renders on the node, the
        // gateway and the metrics, and the probe fills the GPU rows when it
        // lands. The Usage section holds the probe's status region, empty, in
        // the DOM from the page's first render (M6Af), so the region is there
        // before this read is sent. A sample that leaves the GPU part live
        // resets the probe state to none, so the turn back to probe mode reads
        // the probe once.
        if (needsProbe(km)) readProbe(again)
        else setProbeState('none')
        return now
      } finally {
        readsInFlight.current -= 1
      }
    },
    [
      onSignedOut,
      schedulePoll,
      good,
      readProbe,
      showMetrics,
      readCharts,
      readSpeeds,
    ],
  )

  // MT.2: the arrival sends the four reads together; the skeleton holds for
  // the node, the gateway and the metrics (64 LO.5, MT.2).
  useEffect(() => {
    void read(false)
  }, [read])

  // MT.11: the poll pauses while the tab is hidden and reads at once on its
  // return; the node and the gateway are not read for it (64 LO.1). A return
  // that finds a read in flight arms the cadence instead: the tick re-arms
  // while the read runs and reads once it has ended.
  useEffect(() => {
    const onVisible = () => {
      stopPolls()
      if (document.visibilityState !== 'visible') return
      if (pollable()) pollRead.current()
      else if (liveOnRef.current && readsInFlight.current > 0) schedulePoll()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => document.removeEventListener('visibilitychange', onVisible)
  }, [stopPolls, pollable, schedulePoll])

  /** The Live updates switch (MT.12): Off stops the poll at once (a read in
   * flight is let land, its answer shows), On reads once at once and then the
   * cadence goes on; On that finds a read in flight arms the cadence instead,
   * as the tab's return does. It writes nothing to the server. */
  const toggleLive = (on: boolean) => {
    liveOnRef.current = on
    setLiveOn(on)
    stopPolls()
    if (!on) return
    if (pollable()) pollRead.current()
    else if (readsInFlight.current > 0) schedulePoll()
  }

  /** Read again (23 A10.1, 52.9, MT.13): the page stays on screen while the
   * read runs, a second press while one runs sends none, and a status line says
   * when it is done, never after a read that failed. */
  const readAgain = async () => {
    if (reading.current) return
    reading.current = true
    setBusy(true)
    setSaid('')
    setRereads((n) => n + 1)
    try {
      const now = await read(true)
      if (mounted.current && now !== null)
        setSaid(t('node-read-again-done', shown(now)))
    } finally {
      reading.current = false
      if (mounted.current) setBusy(false)
    }
  }

  // The skeleton holds for the speeds' first answer too (SP138.9).
  const waiting =
    node === undefined ||
    gateway === undefined ||
    metrics === undefined ||
    speeds.status === 'pending'

  return (
    <>
      <PageHeading text={host ?? t('nav-this-node')} />
      {waiting ? (
        // The page's skeleton (17a.4, 18 AN.9, MT.2): six lines, the rows of
        // the host list and the engine's to come. It holds for the node, the
        // gateway and the metrics (64 LO.5, MT.2), so the row never pops in
        // under the reader's eye; the probe, read once they have answered,
        // fills the GPU rows when it lands and holds nothing.
        <Loading text={t('node-loading')} shape={<Lines n={6} />} />
      ) : node === null ? (
        // Nobody acted to bring the failure about, so it is no alert (13 N.10).
        <>
          <p>{t('node-failed')}</p>
          <ReadAgain
            onRead={async () => {
              await readAgain()
              focusHeading()
            }}
          />
        </>
      ) : (
        <>
          <p>
            <WithTime
              text={t('node-read-at')}
              iso={readAt.toISOString()}
              at={shown(readAt)}
            />
          </p>
          <PageCopy>
            <button
              type="button"
              className="secondary"
              aria-disabled={busy ? true : undefined}
              onClick={() => void readAgain()}
            >
              {t('read-again')}
            </button>
          </PageCopy>
          <p role="status">{said}</p>
          <dl className="assets">
            <dt>{t('node-host')}</dt>
            <Value value={node.name} />
            <dt>{t('system-os')}</dt>
            <Value value={osValue(node.os)} />
            <dt>{t('system-kernel')}</dt>
            <Value value={node.os === null ? null : node.os.kernel} />
            <dt>{t('app-name')}</dt>
            <Value value={node.version} />
            <dt>{t('node-gateway')}</dt>
            {gateway === null ? (
              <dd className="muted">{t('node-gateway-failed')}</dd>
            ) : gateway.installed ? (
              <dd>
                <StateShape state={gateway.state} />
                {stateLabel(gateway.state)}
              </dd>
            ) : (
              <dd className="muted">{t('node-gateway-not-installed')}</dd>
            )}
          </dl>
        </>
      )}
      {/* The Usage section stands on its own, at one place in the tree in
          every state (M6Af): the page renders it while the reads are open too,
          holding its heading and its empty live region, exposed and not hidden
          (a live region must be exposed before its text changes), so the
          region is in the DOM before the probe read is sent and stays the same
          element through the read. It leaves itself out when the node reply is
          a failure. */}
      {/* 138 SP138.5: the live row stands above all it stops. With no
          observer System alone says so (SP138.10). */}
      {!waiting && node !== null && metrics.kind !== 'unavailable' && (
        <>
          <LiveRow
            at={metrics.kind === 'live' ? metrics.sample.readAt : null}
            on={liveOn}
            onToggle={toggleLive}
          />
          <SpeedsSection read={speeds} instances={instances} />
        </>
      )}
      <Usage
        view={waiting ? undefined : metrics}
        node={node}
        charts={charts}
        chartsFailed={chartsFailed}
        probe={probe}
        probeState={probeState}
        stale={stale}
        onRead={readAgain}
      />
      {/* The Hugging Face section stands at this one place in the tree in both
          the failed and the loaded state (33 E1.1), so the read that carries
          the node from failed to loaded keeps its fiber, not a remount. */}
      {waiting ? null : node === null ? (
        <>
          <HfAccount
            key="hf-account"
            onSignedOut={onSignedOut}
            rereads={rereads}
          />
        </>
      ) : (
        <>
          {/* 79 NM.1: the GPUs section stands right after the System section,
              before the Hugging Face account and the engines. */}
          <h2>{t('node-gpus')}</h2>
          <GpuSection node={node} view={metrics} charts={charts} />
          <HfAccount
            key="hf-account"
            onSignedOut={onSignedOut}
            rereads={rereads}
          />
          <h2>{t('node-engines')}</h2>
          {node.engines.length === 0 && <p>{t('about-no-engine')}</p>}
          {node.engines.map((engine, i) => (
            <Engine key={i} {...engine} />
          ))}
        </>
      )}
    </>
  )
}
