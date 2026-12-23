// A link to a page that opens in a window of its own (brief 129, LW129.1 to
// .3): a plain click opens a popup under the link's target name, so a second
// click reuses that window; a blocked popup, and every other click, is the
// browser's, which follows the link into the same target. No `rel`: `noopener`
// would open a new window each time.
import type { MouseEvent, ReactNode } from 'react'
import { Icon, type IconName } from './Icon.tsx'
import { logHref } from './route.ts'
import { t } from './strings.ts'

export function WindowLink({
  href,
  target,
  icon,
  className,
  height = 640,
  children,
}: {
  href: string
  /** The window's name: one window a name. */
  target: string
  icon?: IconName
  className?: string
  /** The popup's height asked for. */
  height?: number
  children: ReactNode
}) {
  const open = (e: MouseEvent<HTMLAnchorElement>) => {
    if (e.button !== 0 || e.ctrlKey || e.shiftKey || e.altKey || e.metaKey)
      return
    const handle = window.open(href, target, `popup,width=960,height=${height}`)
    if (handle === null) return
    e.preventDefault()
    handle.focus()
  }
  return (
    <a className={className} href={href} target={target} onClick={open}>
      {icon !== undefined && <Icon name={icon} />}
      {children}{' '}
      <span className="visually-hidden">{t('logs-opens-window')}</span>
      <Icon name="external-link" />
    </a>
  )
}

/** The link to a log's window (LW129.1): `log` is the route's rest. */
export function LogLink({ log, words }: { log: string; words: string }) {
  return (
    <WindowLink
      className="instance-show-log"
      href={logHref(log)}
      target={`private-ai-log-${log.replace(/\//g, '-')}`}
      icon="scroll-text"
    >
      {words}
    </WindowLink>
  )
}

/** The link to the gateway's live traffic window (brief 134, LT134.1). */
export function TrafficLink() {
  return (
    <WindowLink
      className="instance-show-log"
      href="#/traffic"
      target="private-ai-traffic"
      icon="waypoints"
      height={860}
    >
      {t('gateway-show-traffic')}
    </WindowLink>
  )
}

/** A link out of a window of its own, which opens in a new tab and says so
 * (LT134.10, technique G201). */
export function NewTabLink({
  href,
  children,
}: {
  href: string
  children: ReactNode
}) {
  return (
    <a href={href} target="_blank" rel="noopener noreferrer">
      {children}{' '}
      <span className="visually-hidden">{t('gateway-traffic-opens-tab')}</span>
      <Icon name="external-link" />
    </a>
  )
}
