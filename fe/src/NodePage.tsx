// The node page (#/node, fe/briefs/18-about-node-info.md, 18 AN.5, AN.8,
// AN.9, AN.10 to AN.14, and fe/briefs/64-small-leftovers.md section A): what is
// installed on this host, read from GET /api/node at every arrival, since an
// engine upgrade does not restart the web service, and from
// GET /api/gateway/enabled beside it for the Gateway row (64 LO.1). The read
// asks the manager, which may spawn its Vulkan child, so the skeleton (17a.4)
// is seen.
import { Fragment, useEffect, useId, useRef, useState } from 'react'
import { readGpuProbe, type GpuProbe } from './GpuSplit.tsx'
import {
  readGateway,
  readNode,
  type GatewayRead,
  type NodeBackend,
  type NodeGpu,
  type NodeGpuVulkan,
  type NodeInfo,
  type NodeOs,
  type NodeVulkan,
} from './node.ts'
import HfAccount from './HfAccount.tsx'
import PageCopy from './PageCopy.tsx'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { Lines, Loading } from './Skeleton.tsx'
import type { SignedOut } from './session.ts'
import { StateShape, stateLabel } from './StateBadge.tsx'
import { t } from './strings.ts'
import { joined, Value } from './Value.tsx'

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

/** One GPU: its heading, and the four facts the page always shows, each a word
 * when the reply has none (18 AN.10 to AN.12). */
function Gpu({
  gpu,
  index,
  vulkan,
}: {
  gpu: NodeGpu
  /** The row's place in the reply, from 0. */
  index: number
  /** What the node's Vulkan device list answered. */
  vulkan: NodeVulkan | null
}) {
  // The heading is numbered from 1 in the reply's order, so two cards of the
  // same model read apart in a screen reader's heading list (WCAG 2.4.6).
  const number = String(index + 1)
  return (
    // The rows are siblings of the heading, as the engine's (H40).
    <Fragment>
      <h3>
        {gpu.name === null
          ? t('node-gpu-title-unnamed', number)
          : t('node-gpu-title', number, gpu.name)}
      </h3>
      <dl className="assets">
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
 * paragraph, never an alert: nobody acted. */
function GpuSection({ node }: { node: NodeInfo }) {
  if (node.gpus === null)
    return (
      <p>
        {node.nodeInfoKey === 'client-unavailable'
          ? t('node-info-unavailable')
          : t('node-info-failed')}
      </p>
    )
  if (node.gpus.length === 0) return <p>{t('node-gpus-none')}</p>
  return (
    <>
      {node.gpus.map((gpu, i) => (
        <Gpu key={i} gpu={gpu} index={i} vulkan={node.vulkan} />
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

/** One row of the memory section (23 A5.1): the card's id and name, the text of
 * its free and total MiB, and a meter of the used part named by that label. */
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
  return (
    <div className="memory-row">
      <p id={labelId}>{label}</p>
      <p>{t('node-gpu-memory', String(free), String(total))}</p>
      <div
        role="meter"
        aria-labelledby={labelId}
        aria-valuemin={0}
        aria-valuemax={total}
        aria-valuenow={used}
      >
        <span style={{ width: `${total === 0 ? 0 : (used / total) * 100}%` }} />
      </div>
    </div>
  )
}

/** Whether the node reply carries a live reading of any card (52.2): the
 * section is live on that alone; a probe-mode reply carries none, and the
 * manager's reply, with `gpus` null, carries none either. */
function isLive(node: NodeInfo | null | undefined): boolean {
  return (
    node != null &&
    node.gpus != null &&
    node.gpus.some((gpu) => gpu.memory != null)
  )
}

/** One row of the live memory section (52.4, 52.5): the card numbered as the
 * GPUs section above, named by its name and its PCI address, and the reading:
 * the free and total MiB with a meter of the used part named by the label, or
 * the muted sentence for the reason there is no reading (52.6). */
function HostMemoryRow({ gpu, index }: { gpu: NodeGpu; index: number }) {
  const labelId = useId()
  const number = String(index + 1)
  const label =
    gpu.name != null && gpu.pci != null
      ? t('node-gpu-memory-host', number, gpu.name, gpu.pci)
      : gpu.pci != null
        ? t('node-gpu-memory-host-unnamed', number, gpu.pci)
        : gpu.name != null
          ? t('node-gpu-title', number, gpu.name)
          : t('node-gpu-title-unnamed', number)
  if (gpu.memory == null)
    return (
      <div className="memory-row">
        <p id={labelId}>{label}</p>
        <p className="muted">
          {gpu.memoryReason === 'memory-no-source'
            ? t('node-gpu-memory-no-source')
            : t('node-gpu-memory-read-failed')}
        </p>
      </div>
    )
  const { totalMib: total, usedMib: used } = gpu.memory
  const free = Math.max(0, total - used)
  const now = Math.min(total, Math.max(0, used))
  return (
    <div className="memory-row">
      <p id={labelId}>{label}</p>
      <p>{t('node-gpu-memory', String(free), String(total))}</p>
      <div
        role="meter"
        aria-labelledby={labelId}
        aria-valuemin={0}
        aria-valuemax={total}
        aria-valuenow={now}
      >
        <span
          style={{ width: total === 0 ? '0%' : `${(now / total) * 100}%` }}
        />
      </div>
    </div>
  )
}

/** The memory section (52.2): live when the node reply carries a reading, the
 * host's rows then and no probe row; otherwise the probe's rows as 23 A5.1
 * revised them, with the sentence for a live read that failed before them
 * (52.7), and the page's failure with Read again for a probe read that
 * answered nothing. */
function MemorySection({
  node,
  probe,
  onRead,
}: {
  node: NodeInfo
  probe: GpuProbe | null
  onRead: () => Promise<void>
}) {
  if (isLive(node)) {
    const at = node.memoryReadAt
    return (
      <>
        <h2>{t('node-gpu-memory-title')}</h2>
        {at != null && !Number.isNaN(Date.parse(at)) && (
          <p>
            <WithTime
              text={t('node-gpu-memory-live')}
              iso={at}
              at={shown(new Date(at))}
            />
          </p>
        )}
        {node.gpus?.map((gpu, i) => (
          <HostMemoryRow key={gpu.pci ?? String(i)} gpu={gpu} index={i} />
        ))}
      </>
    )
  }
  const readFailed =
    node.gpus?.some((gpu) => gpu.memoryReason === 'memory-read-failed') ?? false
  return (
    <>
      <h2>{t('node-gpu-memory-title')}</h2>
      {readFailed && <p>{t('node-gpu-memory-live-failed')}</p>}
      {probe === null ? (
        <>
          <p>{t('node-failed')}</p>
          <ReadAgain onRead={onRead} />
        </>
      ) : (
        <>
          {probe.probedAt !== null &&
            !Number.isNaN(Date.parse(probe.probedAt)) && (
              <p>
                <WithTime
                  text={t('node-gpu-memory-probed')}
                  iso={probe.probedAt}
                  at={shown(new Date(probe.probedAt))}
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

export default function NodePage({
  onSignedOut,
  host,
}: {
  /** Raised when the read answers 401, the session being gone, or 403, the
   * manager refusing its user (18 AN.9, 09 S1b.1). */
  onSignedOut: (reason: SignedOut) => void
  /** The host's name the shell read (brief 34, NL.6), the heading's words;
   * null while that read is open or after it failed. */
  host: string | null
}) {
  // undefined while the read is open, null when it has nothing to show.
  const [node, setNode] = useState<NodeInfo | null | undefined>(undefined)
  // The probe of the engine's devices, null when its read answered nothing
  // (23 A5.1), and the moment both reads were made (23 A10.1).
  const [probe, setProbe] = useState<GpuProbe | null>(null)
  // The Gateway row (64 LO.1): undefined while its read is open, the row when
  // it answered, null when the read failed; a Read again whose gateway read
  // failed keeps the row the page last showed (64 LO.4).
  const [gateway, setGateway] = useState<GatewayRead | undefined>(undefined)
  const [readAt, setReadAt] = useState(() => new Date())
  const [said, setSaid] = useState('')
  // Counts the page's Read again: the Hugging Face section reads its account
  // again at each change (33 E1.5).
  const [rereads, setRereads] = useState(0)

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
  const [busy, setBusy] = useState(false)

  /** The routes 52.2 gives, read in order: GET /api/node first, and
   * GET /api/node/devices only when that reply is not live, so a live node
   * waits for no probe. The gateway read (64 LO.1) is sent with the node read,
   * before either answers. A reread that fails keeps what the page last read
   * (the node, the probe where the probe's read failed, and the Gateway row
   * where the gateway's read failed); the Date when it brought a new node and
   * the page took it, with the moment it says. */
  const read = async (again: boolean): Promise<Date | null> => {
    const seq = ++readSeq.current
    const gw = readGateway()
    const r = await readNode()
    if (!mounted.current || readSeq.current !== seq) return null
    if (r.ended) {
      onSignedOut(r.revoked ? 'revoked' : 'ended')
      return null
    }
    if (again && r.node === null) return null
    const devices = isLive(r.node) ? null : await readGpuProbe()
    const g = await gw
    if (!mounted.current || readSeq.current !== seq) return null
    const now = new Date()
    setNode(r.node)
    setProbe((last) => (again && devices === null ? last : devices))
    setGateway((last) => (again && g === null ? last : g))
    setReadAt(now)
    return now
  }

  useEffect(() => {
    void (async () => {
      // 64 LO.1: the gateway read is sent with the node read, before either
      // answers, and the skeleton holds for both (64 LO.5). The gateway read
      // answers no session (64 decision 4): the node read owns that.
      const gw = readGateway()
      const r = await readNode()
      if (!mounted.current) return
      if (r.ended) {
        onSignedOut(r.revoked ? 'revoked' : 'ended')
        return
      }
      const devices = isLive(r.node) ? null : await readGpuProbe()
      const g = await gw
      if (!mounted.current) return
      setNode(r.node)
      setProbe(devices)
      setGateway(g)
      setReadAt(new Date())
    })()
  }, [onSignedOut])

  // 52.10: while the section is live, one silent re-read when the tab comes
  // back, so the user who stopped an instance comes back to the new figures.
  // It writes no status line, moves no focus and signs nobody out: any answer
  // but a live one changes nothing, and Read again's read runs on its own.
  const live = isLive(node)
  useEffect(() => {
    if (!live) return
    const onVisible = () => {
      if (document.visibilityState !== 'visible' || reading.current) return
      const seq = ++readSeq.current
      void (async () => {
        const r = await readNode()
        if (!mounted.current || readSeq.current !== seq || !isLive(r.node))
          return
        setNode(r.node)
        setReadAt(new Date())
      })()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => document.removeEventListener('visibilitychange', onVisible)
  }, [live])

  /** Read again (23 A10.1, 52.9): the page stays on screen while the read
   * runs, a second press while one runs sends none, and a status line says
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

  return (
    <>
      <PageHeading text={host ?? t('nav-this-node')} />
      {node === undefined || gateway === undefined ? (
        // The page's skeleton (17a.4, 18 AN.9): six lines, the rows of the
        // host list and the engine's to come. It holds while any of the page's
        // reads is open, the gateway read included (64 LO.5), so the row never
        // pops in under the reader's eye.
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
          <HfAccount
            key="hf-account"
            onSignedOut={onSignedOut}
            rereads={rereads}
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
          <h2>{t('node-gpus')}</h2>
          <GpuSection node={node} />
          <MemorySection node={node} probe={probe} onRead={readAgain} />
        </>
      )}
    </>
  )
}
