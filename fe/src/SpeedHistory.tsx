// The speeds' history windows (fe/briefs/136-speed-charts.md, slice SH8b):
// `#/speeds`, every configuration with a history, and `#/speeds/<config>`,
// one configuration's prefill, generation and conversation length.
import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import { engineName } from './engines.ts'
import { rate } from './GatewayTree.tsx'
import { Icon } from './Icon.tsx'
import {
  instanceName,
  type Instance,
  type InstancesStore,
} from './Instances.tsx'
import {
  useArrivalFocus,
  useLiveWindow,
  type Ends,
  type Verdict,
} from './LiveWindow.tsx'
import {
  Figures,
  RangePicker,
  ends,
  iso,
  r3,
  runsOf,
  shown,
  stepPath,
  yOf,
} from './NodeHistory.tsx'
import { RANGES, type HistoryRange } from './node.ts'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { Box, Loading, LoadingText } from './Skeleton.tsx'
import {
  fetchSpeeds,
  notCounted,
  scaleTop,
  type SpeedsAnswer,
} from './Speeds.tsx'
import { t } from './strings.ts'

type SpeedRange = HistoryRange | '1y'
const SPEED_RANGES: readonly SpeedRange[] = [...RANGES, '1y']
const DAY = 86400

/** The seconds between two reads of each range: its step, a minute at least
 * and an hour at most (LT136.24). */
const PACE: Record<SpeedRange, number> = {
  '1h': 60,
  '4h': 60,
  '24h': 120,
  '7d': 900,
  '30d': 3600,
  '1y': 3600,
}
/** The time each range holds, the shortest first (LT136.17). */
const HOLDS: [SpeedRange, number][] = [
  ['24h', DAY],
  ['7d', 7 * DAY],
  ['30d', 30 * DAY],
]

const isNumber = (v: unknown): v is number =>
  typeof v === 'number' && Number.isFinite(v)

type Listed = {
  config: string
  name: string
  engine: string
  instances: string[]
  first: number
  last: number
}

type ListRead =
  | { kind: 'ok'; rows: Listed[] }
  | { kind: 'unavailable' | 'failed' | 'ended' | 'revoked' }

function listedIn(v: unknown): Listed | null {
  if (
    !isRecord(v) ||
    typeof v.config !== 'string' ||
    typeof v.name !== 'string' ||
    typeof v.engine !== 'string' ||
    !Array.isArray(v.instances) ||
    !isNumber(v.first) ||
    !isNumber(v.last)
  )
    return null
  return {
    config: v.config,
    name: v.name,
    engine: v.engine,
    instances: v.instances.filter((i) => typeof i === 'string'),
    first: v.first,
    last: v.last,
  }
}

/** A read of the speeds' routes: its body, or how it failed. */
async function readBody(path: string) {
  try {
    const reply = await call(path)
    if (sessionEnded(reply)) return { kind: 'ended' as const }
    if (sessionRevoked(reply)) return { kind: 'revoked' as const }
    if (
      reply.status === 503 &&
      apiError(reply.body)?.key === 'metrics-unavailable'
    )
      return { kind: 'unavailable' as const }
    if (!reply.ok || !isRecord(reply.body)) return { kind: 'failed' as const }
    return { kind: 'ok' as const, body: reply.body }
  } catch {
    return { kind: 'failed' as const }
  }
}

async function readList(): Promise<ListRead> {
  const read = await readBody('/api/gateway/speeds/configurations')
  if (read.kind !== 'ok') return read
  const { configurations } = read.body
  if (!Array.isArray(configurations)) return { kind: 'failed' }
  return {
    kind: 'ok',
    rows: configurations
      .map(listedIn)
      .filter((c) => c !== null)
      .sort((a, b) => b.last - a.last),
  }
}

/** What names a configuration and its instances beside the history: the live
 * speeds and the manager's list, each null when it did not answer. */
type Known = {
  live: SpeedsAnswer | null
  instances: Instance[] | null
}

/** The list, the live speeds and the instances, read together (LT136.14,
 * SP138.14). The list's own answer stands without the two others. */
function useConfigurations(
  store: InstancesStore,
  onSignedOut: Ends['onSignedOut'],
) {
  const [list, setList] = useState<ListRead | null>(null)
  const [live, setLive] = useState<Known['live'] | undefined>(undefined)
  const [instances, setInstances] = useState<Known['instances'] | undefined>(
    undefined,
  )

  const read = useCallback(async () => {
    const rows = readList().then((got) => {
      if (got.kind === 'ended' || got.kind === 'revoked') onSignedOut(got.kind)
      else setList(got)
    })
    void fetchSpeeds().then((got) => {
      if (got.kind === 'ended' || got.kind === 'revoked') onSignedOut(got.kind)
      else setLive(got.kind === 'ok' ? got.data : null)
    })
    void store
      .read()
      .then((got) => setInstances(Array.isArray(got) ? got : null))
    await rows
  }, [store, onSignedOut])

  useEffect(() => {
    void read()
  }, [read])

  const known: Known = {
    live: live ?? null,
    instances: instances ?? null,
  }
  const all = live !== undefined && instances !== undefined
  const again = () => {
    setList(null)
    return read()
  }
  return { list, known, all, again }
}

function nameOfInstance(known: Known, id: string): string {
  const found = known.instances?.find((i) => i.id === id)
  return found === undefined ? id : instanceName(found)
}

/** Whether no running instance serves the configuration, said only when both
 * reads answered and none of its instances may (SP138.27). */
function notRunning(
  config: string,
  instances: string[],
  { live, instances: list }: Known,
): boolean {
  if (live === null || list === null || !live.accounted) return false
  const current = live.configurations.find((c) => c.config === config)?.current
  return (
    !list.some((i) => i.state === 'active' && current?.includes(i.id)) &&
    !notCounted(live, list).some((i) => instances.includes(i.id))
  )
}

/** The muted line under a configuration's name: engine, instances, `more`, and
 * that it is not running now. */
function Who({
  config,
  engine,
  instances,
  known,
  more,
  children,
}: {
  config: string
  engine: string
  instances: string[]
  known: Known
  more?: string
  /** The line's last item. */
  children?: ReactNode
}) {
  return (
    <p className="muted metric-figures">
      <span>{engineName(engine)}</span>{' '}
      <span>{instances.map((id) => nameOfInstance(known, id)).join(', ')}</span>{' '}
      {more !== undefined && <span>{more}</span>}{' '}
      {notRunning(config, instances, known) && (
        <span>{t('speeds-not-offered')}</span>
      )}{' '}
      {children}
    </p>
  )
}

/** The h1 of a window with no charts to read. */
function Heading() {
  useArrivalFocus(true)
  return (
    <div className="logs-bar metric-bar">
      <PageHeading text={t('speeds-history')} />
    </div>
  )
}

const AllLink = () => <a href="#/speeds">{t('speeds-all')}</a>

function Unknown() {
  return (
    <>
      <Heading />
      <p className="logs-message">{t('speeds-unknown')}</p>
      <p>
        <AllLink />
      </p>
    </>
  )
}

function Failure({
  unavailable,
  alert,
  onRead,
}: {
  unavailable: boolean
  alert?: boolean
  onRead: () => Promise<void>
}) {
  return (
    <>
      <p role={alert ? 'alert' : undefined}>
        {unavailable ? t('speeds-unavailable') : t('node-history-failed')}
      </p>
      <ReadAgain onRead={() => onRead().then(focusHeading)} />
    </>
  )
}

type Props = Ends & { store: InstancesStore }

export default function SpeedHistory({
  config,
  ...props
}: Props & { config?: string | null }) {
  if (config === undefined) return <List {...props} />
  return config === null ? <Unknown /> : <One config={config} {...props} />
}

function List({ store, onSignedOut }: Props) {
  const { list, known, again } = useConfigurations(store, onSignedOut)
  return (
    <>
      <Heading />
      <div className="metric-charts">
        {list === null ? (
          <Loading
            text={t('speeds-list-loading')}
            shape={
              <div className="metric-skeleton">
                <Box />
              </div>
            }
          />
        ) : list.kind !== 'ok' ? (
          <Failure unavailable={list.kind === 'unavailable'} onRead={again} />
        ) : list.rows.length === 0 ? (
          <p>{t('speeds-list-empty')}</p>
        ) : (
          <ul className="plain metric-list" role="list">
            {list.rows.map((row) => (
              <li key={row.config} className="node-history-chart">
                <p className="mono">
                  <a href={`#/speeds/${row.config}`}>{row.name}</a>
                </p>
                <Who
                  {...row}
                  known={known}
                  more={t('speeds-last-answer', shown(row.last))}
                />
              </li>
            ))}
          </ul>
        )}
      </div>
    </>
  )
}

type Subject = {
  config: string
  name: string
  engine: string
  instances: string[]
  /** The first answer kept, absent for one the history does not list. */
  first?: number
  /** The range at arrival. */
  range: SpeedRange
  /** The history holds no answer of it, as far as the list could say. */
  fresh: boolean
}

function arrival(last: number): SpeedRange {
  const ago = Date.now() / 1000 - last
  return HOLDS.find(([, holds]) => ago < holds)?.[0] ?? '1y'
}

/** The configuration as the list, else the live speeds, name it (LT136.16). */
function subjectOf(
  config: string,
  list: ListRead,
  known: Known,
): Subject | null {
  const listed =
    list.kind === 'ok' ? list.rows.find((c) => c.config === config) : undefined
  if (listed !== undefined)
    return { ...listed, range: arrival(listed.last), fresh: false }
  const running = known.live?.configurations.find((c) => c.config === config)
  if (running === undefined) return null
  return {
    config,
    name: running.name,
    engine: running.engine,
    instances: running.instances,
    range: '24h',
    fresh: list.kind === 'ok',
  }
}

function One({ config, store, ...ending }: Props & { config: string }) {
  const { list, known, all, again } = useConfigurations(
    store,
    ending.onSignedOut,
  )
  // Set once: a later read of the names never restarts the charts.
  const [subject, setSubject] = useState<Subject | null>(null)
  if (subject === null && list !== null && all) {
    const found = subjectOf(config, list, known)
    if (found !== null) setSubject(found)
  }
  if (subject !== null)
    return <Charts subject={subject} known={known} {...ending} />
  if (list === null || !all)
    return <LoadingText text={t('node-history-loading')} />
  if (list.kind === 'ok') return <Unknown />
  return (
    <>
      <Heading />
      <div className="metric-charts">
        <Failure unavailable={list.kind === 'unavailable'} onRead={again} />
      </div>
    </>
  )
}

type Point = { rate: number; context: number | null } | null
type Average = { rate: number; context: number } | null
type Mark = {
  t: number
  instance: string
  kind: 'settings' | 'version'
  version: string
  before: Side | null
  after: Side | null
}
/** The averages on one side of a change. */
type Side = { answers: number; prefill: Average; generation: Average }
type Series = {
  untimed: number
  average: { prefill: Average; generation: Average }
  marks: Mark[]
  prefill: Point[]
  generation: Point[]
}
type History = {
  range: SpeedRange
  step: number
  start: number
  series: Series | null
}
type Read =
  | { kind: 'ok'; history: History }
  | { kind: 'unavailable' | 'failed' | 'ended' | 'revoked' }

const pointIn = (v: unknown): Point =>
  isRecord(v) && isNumber(v.rate)
    ? { rate: v.rate, context: isNumber(v.context) ? v.context : null }
    : null

const averageIn = (v: unknown): Average =>
  isRecord(v) && isNumber(v.rate) && isNumber(v.context)
    ? { rate: v.rate, context: v.context }
    : null

const sideIn = (v: unknown): Side | null =>
  isRecord(v) && isNumber(v.answers)
    ? {
        answers: v.answers,
        prefill: averageIn(v.prefill),
        generation: averageIn(v.generation),
      }
    : null

/** A change of a kind the page knows; any other is not drawn (section 8). */
function marksIn(v: unknown): Mark[] {
  if (!Array.isArray(v)) return []
  return v.flatMap((m: unknown): Mark[] =>
    isRecord(m) &&
    isNumber(m.t) &&
    typeof m.instance === 'string' &&
    (m.kind === 'settings' || m.kind === 'version')
      ? [
          {
            t: m.t,
            instance: m.instance,
            kind: m.kind,
            version: typeof m.version === 'string' ? m.version : '',
            before: sideIn(m.before),
            after: sideIn(m.after),
          },
        ]
      : [],
  )
}

function seriesIn(v: Record<string, unknown>): Series | null {
  if (!Array.isArray(v.prefill) || !Array.isArray(v.generation)) return null
  const average = isRecord(v.average) ? v.average : {}
  return {
    untimed: isNumber(v.untimed) ? v.untimed : 0,
    average: {
      prefill: averageIn(average.prefill),
      generation: averageIn(average.generation),
    },
    marks: marksIn(v.marks),
    prefill: v.prefill.map(pointIn),
    generation: v.generation.map(pointIn),
  }
}

async function readSpeeds(
  range: SpeedRange,
  config: string,
  instance: string | null,
  poll: boolean,
): Promise<Read> {
  const read = await readBody(
    `/api/gateway/speeds?range=${range}&config=${config}` +
      (instance === null ? '' : `&instance=${instance}`) +
      (poll ? '&poll=1' : ''),
  )
  if (read.kind !== 'ok') return read
  const { step, start, configurations } = read.body
  if (!isNumber(step) || !isNumber(start) || !Array.isArray(configurations))
    return { kind: 'failed' }
  const one: unknown = configurations.find(
    (c) => isRecord(c) && c.config === config,
  )
  const series = isRecord(one) ? seriesIn(one) : null
  return { kind: 'ok', history: { range, step, start, series } }
}

const judge = (read: Read): Verdict =>
  read.kind === 'ok' || read.kind === 'ended' || read.kind === 'revoked'
    ? read.kind
    : 'none'

function Charts({
  subject,
  known,
  onSignedOut,
  onRenewed,
}: Ends & { subject: Subject; known: Known }) {
  const [range, setRange] = useState(subject.range)
  const [instance, setInstance] = useState<string | null>(null)
  const uid = useId()
  // Read where the read is made, at once after a pick.
  const asked = useRef({
    range: subject.range,
    instance: null as string | null,
  })
  const read = useCallback(
    (poll: boolean) =>
      readSpeeds(
        asked.current.range,
        subject.config,
        asked.current.instance,
        poll,
      ),
    [subject.config],
  )
  const { view, again, figures, bar, dialog } = useLiveWindow({
    read,
    judge,
    step: PACE[range],
    onSignedOut,
    onRenewed,
  })
  // Known from the live speeds alone until a read brings its history (LT136.22).
  const [fresh, setFresh] = useState(subject.fresh)
  if (
    fresh &&
    view.kind === 'read' &&
    view.data.kind === 'ok' &&
    view.data.history.series !== null
  )
    setFresh(false)
  const title = t('speeds-title-of', subject.name)
  useArrivalFocus(true)

  function pickRange(next: SpeedRange) {
    asked.current.range = next
    setRange(next)
    void again(true)
  }

  function pickInstance(next: string | null) {
    asked.current.instance = next
    setInstance(next)
    void again(true)
  }

  const several = subject.instances.length >= 2
  return (
    <>
      {bar(
        title,
        <RangePicker
          ranges={SPEED_RANGES}
          range={range}
          onRange={pickRange}
          className="metric-range"
          legendClass="visually-hidden"
        />,
      )}
      <div className="metric-charts">
        <div className="node-history-chart">
          <Who
            {...subject}
            known={known}
            more={
              subject.first === undefined
                ? undefined
                : t('speeds-since', shown(subject.first))
            }
          >
            <AllLink />
          </Who>
        </div>
        {several && (
          <fieldset className="metric-range">
            <legend>{t('speeds-instances')}</legend>
            <div className="field-control">
              {[null, ...subject.instances].map((id) => (
                <label key={id ?? ''}>
                  <input
                    type="radio"
                    name={uid}
                    checked={instance === id}
                    onChange={() => pickInstance(id)}
                  />
                  {id === null
                    ? t('speeds-instances-all')
                    : nameOfInstance(known, id)}
                </label>
              ))}
            </div>
          </fieldset>
        )}
        {subject.instances
          .filter((id) => known.live?.unread.includes(id))
          .map((id) => (
            <p key={id} className="notice">
              <Icon name="triangle-alert" />
              <span>{t('speeds-unread', nameOfInstance(known, id))}</span>
            </p>
          ))}
        {view.kind === 'loading' ? (
          <Loading
            key={view.n}
            text={t('node-history-loading')}
            shape={
              <div className="metric-skeleton">
                <Box />
                <Box />
                <Box />
              </div>
            }
          />
        ) : view.data.kind !== 'ok' ? (
          <Failure
            unavailable={view.data.kind === 'unavailable'}
            alert={view.alert}
            onRead={() => again(true)}
          />
        ) : (
          <Read
            history={view.data.history}
            fresh={fresh}
            nameOf={
              several && instance === null
                ? (id) => nameOfInstance(known, id)
                : null
            }
            onFigures={figures}
          />
        )}
      </div>
      {dialog}
    </>
  )
}

/** One answer: the charts, what stands under them and the changes. */
function Read({
  history,
  fresh,
  nameOf,
  onFigures,
}: {
  history: History
  fresh: boolean
  /** Names a change's instance, null when the charts are one instance's. */
  nameOf: ((id: string) => string) | null
  onFigures: () => void
}) {
  const { range, step, start, series } = history
  const scope = (
    <>
      <p className="muted">{t('speeds-scope')}</p>
      {series !== null && series.untimed > 0 && (
        <p className="muted">
          {t('speeds-untimed', series.untimed.toLocaleString())}
        </p>
      )}
    </>
  )
  // Nothing to draw: the one sentence, and no charts (LT136.22).
  if (
    series === null ||
    [...series.prefill, ...series.generation].every((p) => p === null)
  )
    return (
      <>
        <p>
          {fresh
            ? t('speeds-empty')
            : range === '1y'
              ? t('speeds-range-empty-year')
              : t('speeds-range-empty')}
        </p>
        {scope}
      </>
    )
  const { prefill, generation } = series
  const length = generation.map((g, i) => g?.context ?? prefill[i]?.context)
  // The changes inside the range, newest first (LT136.23), numbered by place
  // from the oldest.
  const marks = series.marks
    .filter((m) => m.t >= start && m.t < start + prefill.length * step)
    .sort((a, b) => b.t - a.t)
  const placeOf = (m: Mark) => Math.floor((m.t - start) / step)
  const places = [...new Set(marks.map(placeOf))].sort((a, b) => a - b)
  const shared = {
    range,
    step,
    start,
    at: places.map((place) => place + 0.5),
  }
  const speed = (label: string, points: Point[], average: Average) => (
    <SpeedChart
      {...shared}
      label={label}
      values={points.map((p) => p?.rate ?? null)}
      unit="tokens/s"
      sentence={
        average &&
        t(
          'speeds-summary',
          rate(average.rate),
          Math.round(average.context).toLocaleString(),
        )
      }
      table={{ points, onFigures }}
    />
  )
  return (
    <>
      {speed(t('speeds-prefill'), prefill, series.average.prefill)}
      {speed(t('speeds-generation'), generation, series.average.generation)}
      <SpeedChart
        {...shared}
        label={t('speeds-length')}
        values={length.map((v) => v ?? null)}
        unit="tokens"
        sentence={t('speeds-length-note')}
      />
      {scope}
      {marks.length > 0 && (
        <Changes
          marks={marks}
          numberOf={(m) => places.indexOf(placeOf(m)) + 1}
          nameOf={nameOf}
        />
      )}
    </>
  )
}

type ChangesProps = {
  /** The changes shown, newest first. */
  marks: Mark[]
  numberOf: (m: Mark) => number
  nameOf: ((id: string) => string) | null
}

const changeWords = (m: Mark) =>
  m.kind === 'settings'
    ? t('speeds-change-settings')
    : t('speeds-change-version', m.version)

function ChangeLine({
  mark,
  what,
  numberOf,
  nameOf,
}: Omit<ChangesProps, 'marks'> & { mark: Mark; what: string }) {
  return (
    <>
      <strong aria-hidden="true">{numberOf(mark)}</strong>{' '}
      <time dateTime={iso(mark.t)}>{shown(mark.t)}</time> <span>{what}</span>{' '}
      {nameOf !== null && <span>{nameOf(mark.instance)}</span>}
    </>
  )
}

/** The changes: a list, or, when any carries the averages before and after it,
 * a table of them (brief 137). */
function Changes({ marks, ...line }: ChangesProps) {
  const headingId = useId()
  const sided = marks.some((m) => m.before !== null || m.after !== null)
  return (
    <div className="node-history-chart">
      <h2 id={headingId}>{t('speeds-changes')}</h2>
      {sided ? (
        <SidesTable headingId={headingId} marks={marks} {...line} />
      ) : (
        <ul className="plain">
          {marks.map((m, i) => (
            <li key={i} className="metric-figures">
              <ChangeLine mark={m} what={changeWords(m)} {...line} />
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

function SidesTable({
  headingId,
  marks,
  ...line
}: ChangesProps & { headingId: string }) {
  // Two changes of one instance at one moment are one group (BA137.4).
  const groups = new Map<string, Mark[]>()
  for (const m of marks) {
    const key = `${m.instance} ${m.t}`
    groups.set(key, [...(groups.get(key) ?? []), m])
  }
  // The newest group of each instance: its After is still growing.
  const newest = new Map<string, string>()
  for (const [key, [m]] of groups)
    if (!newest.has(m!.instance)) newest.set(m!.instance, key)
  const column = (label: string, unit: string) => (
    <th scope="col">
      {label} <span>({unit})</span>
    </th>
  )
  return (
    <>
      <p>
        {t('speeds-changes-note')} {t('speeds-changes-scope')}
      </p>
      <div
        className="table-scroll"
        role="region"
        tabIndex={0}
        aria-labelledby={headingId}
      >
        <table className="node-history-table" aria-labelledby={headingId}>
          <thead>
            <tr>
              <td />
              {column(t('speeds-prefill'), 'tokens/s')}
              {column(t('speeds-generation'), 'tokens/s')}
              {column(t('speeds-changes-length'), 'tokens')}
            </tr>
          </thead>
          {[...groups].map(([key, group]) => {
            const mark = group[0]!
            const version = group.find((m) => m.kind === 'version')
            const both =
              version !== undefined && group.some((m) => m.kind === 'settings')
            const before = group.find((m) => m.before !== null)?.before ?? null
            const after = group.find((m) => m.after !== null)?.after ?? null
            return (
              <tbody key={key}>
                <tr>
                  <th scope="rowgroup" colSpan={4}>
                    <span>
                      <ChangeLine
                        mark={mark}
                        what={
                          both
                            ? t('speeds-change-both', version.version)
                            : changeWords(mark)
                        }
                        {...line}
                      />
                    </span>
                  </th>
                </tr>
                {(before !== null || after !== null) && (
                  <>
                    <SideRow name={t('speeds-before')} side={before} />
                    <SideRow
                      name={
                        newest.get(mark.instance) === key
                          ? t('speeds-after-growing')
                          : t('speeds-after')
                      }
                      side={after}
                    />
                  </>
                )}
              </tbody>
            )
          })}
        </table>
      </div>
    </>
  )
}

function SideRow({ name, side }: { name: string; side: Side | null }) {
  const sentence = (words: string) => (
    <td colSpan={3} className="muted">
      {words}
    </td>
  )
  const speed = (average: Average) =>
    average === null ? (
      <td className="muted">{t('speeds-side-none')}</td>
    ) : (
      <td>{rate(average.rate)}</td>
    )
  const length = side?.generation?.context ?? side?.prefill?.context
  return (
    <tr>
      <th scope="row">
        {name}{' '}
        {side !== null && (
          <span className="muted">
            {side.answers === 1
              ? t('speeds-answers-one')
              : t('speeds-answers', side.answers.toLocaleString())}
          </span>
        )}
      </th>
      {side === null ? (
        sentence(t('speeds-side-unknown'))
      ) : length === undefined ? (
        sentence(t('speeds-side-few'))
      ) : (
        <>
          {speed(side.prefill)}
          {speed(side.generation)}
          <td>{Math.round(length).toLocaleString()}</td>
        </>
      )}
    </tr>
  )
}

/** The range's two ends under a plot: dates alone, in UTC as its steps are,
 * at a year (LT136.19). */
function endsOf(range: SpeedRange, from: number, to: number): string[] {
  if (range !== '1y') return ends(range, from, to)
  return [from, to].map((sec) =>
    new Date(sec * 1000).toLocaleDateString(undefined, {
      dateStyle: 'medium',
      timeZone: 'UTC',
    }),
  )
}

/** The changes' numbers over a plot: places nearer than 6 % of its width to
 * the one before are one label (LT136.23). */
function Numbers({ at, width }: { at: number[]; width: number }) {
  const groups: { from: number; to: number; left: number; right: number }[] = []
  at.forEach((place, i) => {
    const x = place / width
    const last = groups.at(-1)
    if (last !== undefined && x - last.right < 0.06) {
      last.to = i + 1
      last.right = x
    } else groups.push({ from: i + 1, to: i + 1, left: x, right: x })
  })
  return (
    <div className="speed-marks">
      {groups.map(({ from, to, left, right }) => (
        <span key={from} style={{ left: `${(left + right) * 50}%` }}>
          {from === to ? from : `${from}\u2013${to}`}
        </span>
      ))}
    </div>
  )
}

/** One chart (LT136.19 to .21): the line filled to 0 over the range's places,
 * a gap drawing nothing, on a top of its own; `table` gives it Figures. */
function SpeedChart({
  label,
  values,
  unit,
  sentence,
  table,
  range,
  step,
  start,
  at,
}: {
  label: string
  values: (number | null)[]
  unit: string
  sentence: string | null
  table?: { points: Point[]; onFigures: () => void }
  range: SpeedRange
  step: number
  start: number
  /** Where the changes stand, in places. */
  at: number[]
}) {
  const headingId = useId()
  const points = values.map((v, i) =>
    v === null ? null : { t: start + i * step, min: v, avg: v, max: v },
  )
  const drawn = values.filter((v) => v !== null)
  const top = scaleTop(Math.max(0, ...drawn))
  // At a year the last step is a day still filling: its own, not its end.
  const to = start + (values.length - (range === '1y' ? 1 : 0)) * step
  const [first, last] = endsOf(range, start, to)
  return (
    <section className="node-history-chart metric-chart speed-chart">
      <h2 id={headingId}>{label}</h2>
      {drawn.length === 0 ? (
        <p className="muted">{t('node-history-no-samples')}</p>
      ) : (
        sentence !== null && <p>{sentence}</p>
      )}
      <div aria-hidden="true">
        {at.length > 0 && <Numbers at={at} width={values.length} />}
        <div className="node-history-plot">
          {drawn.length > 0 && (
            <>
              <span className="node-history-axis-top">
                {top.toLocaleString()} <span>{unit}</span>
              </span>
              <span className="node-history-axis-zero">0</span>
            </>
          )}
          <svg viewBox={`0 0 ${values.length} 100`} preserveAspectRatio="none">
            {[0, 100].map((y) => (
              <line
                key={y}
                className="node-history-rule"
                x1={0}
                y1={y}
                x2={values.length}
                y2={y}
                vectorEffect="non-scaling-stroke"
              />
            ))}
            {runsOf(points, step).map((run) => {
              if (run.kind !== 'points') return null
              const line = stepPath(
                run.from,
                run.points.map((p) => r3(yOf(p.avg, top))),
              )
              return (
                <g key={run.from}>
                  <path
                    className="node-history-band"
                    d={`${line} V 100 H ${run.from} Z`}
                  />
                  <path
                    className="node-history-avg"
                    d={line}
                    vectorEffect="non-scaling-stroke"
                  />
                </g>
              )
            })}
            {at.map((x, i) => (
              <line
                key={i}
                className="metric-mark"
                x1={x}
                y1={0}
                x2={x}
                y2={100}
                vectorEffect="non-scaling-stroke"
              />
            ))}
          </svg>
          <div className="node-history-times">
            <time dateTime={iso(start)}>{first}</time>
            <time dateTime={iso(to)}>{last}</time>
          </div>
        </div>
      </div>
      {table !== undefined && drawn.length > 0 && (
        <SpeedFigures
          label={label}
          headingId={headingId}
          range={range}
          step={step}
          start={start}
          {...table}
        />
      )}
    </section>
  )
}

/** The table of a speed chart (LT136.21): one row a point, one a run of
 * gaps. */
function SpeedFigures({
  label,
  headingId,
  points,
  range,
  step,
  start,
  onFigures,
}: {
  label: string
  headingId: string
  points: Point[]
  range: SpeedRange
  step: number
  start: number
  onFigures: () => void
}) {
  const format = new Intl.DateTimeFormat(
    undefined,
    range === '1y'
      ? { dateStyle: 'medium', timeZone: 'UTC' }
      : {
          dateStyle: 'medium',
          timeStyle: range === '1h' || range === '4h' ? 'medium' : 'short',
        },
  )
  const time = (sec: number) => (
    <time dateTime={iso(sec)}>{format.format(sec * 1000)}</time>
  )
  const [gapBefore, gapAfter] = t('speeds-gap').split('{0}')
  const timed = points.map((p, i) =>
    p === null
      ? null
      : {
          t: start + i * step,
          min: p.rate,
          avg: p.rate,
          max: p.rate,
          context: p.context,
        },
  )
  return (
    <Figures
      label={label}
      headingId={headingId}
      onFigures={onFigures}
      head={[
        t('node-history-time'),
        t('speeds-column'),
        t('speeds-length-column'),
      ]}
    >
      {() =>
        runsOf(timed, step).flatMap((run) =>
          run.kind === 'gap'
            ? [
                <tr key={run.start}>
                  <td>{time(run.start)}</td>
                  <td colSpan={2}>
                    {gapBefore}
                    {time(run.end)}
                    {gapAfter}
                  </td>
                </tr>,
              ]
            : run.points.map((p, i) => {
                const context = timed[run.from + i]!.context
                return (
                  <tr key={p.t}>
                    <td>{time(p.t)}</td>
                    <td>{rate(p.avg)}</td>
                    <td>
                      {context !== null && Math.round(context).toLocaleString()}
                    </td>
                  </tr>
                )
              }),
        )
      }
    </Figures>
  )
}
