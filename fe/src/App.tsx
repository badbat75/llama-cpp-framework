// The app shell (fe/briefs/01-server.md, section 2.1): skip link, banner,
// nav and main; the session read once on start; the page of the hash route;
// leaving a page with unsaved changes asks first (38), the browser's Back,
// Forward and a typed address too (G1). The web UI's own address moving
// (fe/briefs/57-web-address-save.md, 57 WA.7, NS5d) is the app's terminal
// state: the nav, the Menu button and the session bar go, one panel takes
// main, and from the 200 on the app sends no request and hears no sign-out.
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
} from 'react'
import { flushSync } from 'react-dom'
import About from './About.tsx'
import { call, isRecord } from './api.ts'
import { CommandText } from './CommandText.tsx'
import { DiscardDialog } from './Dialog.tsx'
import { Icon } from './Icon.tsx'
import InstancePage from './InstancePage.tsx'
import InstanceProfileModelEntry from './InstanceProfileModelEntry.tsx'
import InstanceProfilePage from './InstanceProfilePage.tsx'
import InstanceProfiles from './InstanceProfiles.tsx'
import { NamesContext, useNamesStore } from './names.ts'
import { EnginesContext, useEnginesStore } from './engines.ts'
import {
  instancesStore,
  instanceName,
  type Instance,
  type InstancesStore,
  type NameOf,
  useInstanceNames,
} from './Instances.tsx'
import LogScreen from './LogScreen.tsx'
import { Mark } from './Mark.tsx'
import ModelProfiles, { type Sort } from './ModelProfiles.tsx'
import NotFound from './NotFound.tsx'
import Overview from './Overview.tsx'
import { FocusRequest } from './PageHeading.tsx'
import { currentEntryKey, holdScroll } from './ScrollKeep.ts'
import ModelProfilePage from './ModelProfilePage.tsx'
import NodePage from './NodePage.tsx'
import SettingsGateway from './SettingsGateway.tsx'
import SettingsNetwork from './SettingsNetwork.tsx'
import SettingsSystem from './SettingsSystem.tsx'
import { instanceHref, legacyHref, parseRoute, type Route } from './route.ts'
import {
  readSession,
  signOut,
  type Session,
  type SignedOut,
} from './session.ts'
import SignIn from './SignIn.tsx'
import { Box, Line, Loading } from './Skeleton.tsx'
import ServerProfilePage from './ServerProfilePage.tsx'
import { type MovedCommand } from './WebBindSection.tsx'
import ServerProfiles from './ServerProfiles.tsx'
import { ThemeSwitch } from './ThemeSwitch.tsx'
import { t } from './strings.ts'
import { readVersionInfo } from './version.ts'

/**
 * The old `#/models` bookmark of 05b (fe/briefs/05b-profiles-nav.md, 5b.8 and
 * 5b.9): the address in the bar becomes what it stands for, `legacyHref`, by
 * replaceState, which adds no history entry and fires no hashchange of its
 * own, and keeps the path and the query. The hash to route on: the rewritten
 * one, and `hash` for every address that is not an old one.
 */
function rewriteLegacy(hash: string): string {
  const target = legacyHref(hash)
  if (target === null) return hash
  replaceTo(target)
  return target
}

/**
 * The address in the bar becomes `href`, with no history entry and no
 * hashchange of its own: the same rewrite as an old bookmark (5b.8), used for
 * the `#/sign-in` alias of 09 S1a.9 and S1a.10. The path and the query are
 * kept.
 */
function replaceTo(href: string) {
  history.replaceState(
    null,
    '',
    `${window.location.pathname}${window.location.search}${href}`,
  )
}

/**
 * The nav's one read of the gateway's installed state (fe/briefs/
 * 62-gateway-menu-entry.md, 62 GE.1, GE.2): true when the Settings group's
 * Gateway entry shows, which is when the read answered 200 with
 * `installed: true` or failed of any kind (a status other than 200, a body
 * without a boolean `installed`, a body that is not JSON, no answer): 62
 * decision 3, a failure keeps the entry rather than hide a gateway the node
 * has, the page then showing its own error and Read again.
 */
async function readGatewayInstalled(): Promise<boolean> {
  try {
    const reply = await call('/api/gateway/enabled')
    return !(reply.ok && isRecord(reply.body) && reply.body.installed === false)
  } catch {
    return true
  }
}

/**
 * What the sign-in page says about a session that ended: `ended` when a read
 * answered 401, `revoked` when the manager refused its user, `none` when the
 * visitor signed out themselves or never signed in (09 S1b.3, S1b.5).
 */
type Notice = 'none' | 'ended' | 'revoked'

export default function App() {
  // The route reads the rewritten address, so an old bookmark opens its page
  // with no flash of the not-found page; the effect below puts the same
  // address in the bar.
  const [hash, setHash] = useState(
    () => legacyHref(window.location.hash) ?? window.location.hash,
  )
  // undefined while the session is read, null when signed out.
  const [session, setSession] = useState<Session | null | undefined>(undefined)
  // The Model profiles list's filter text, kept for the tab's life by the
  // owner who typed it, so it outlives the page (02-models.md, 62 and 62a).
  const [filter, setFilter] = useState<{ owner: string; text: string } | null>(
    null,
  )
  // The Model profiles list's sort, kept for the tab's life as the filter is,
  // so it outlives the page (brief 17, U17c).
  const [sort, setSort] = useState<Sort | null>(null)
  // The logs filter text, kept for the logs page's life (71 LG.16): the log
  // screen is keyed by the address, so a picker change remounts it, and the
  // text has to live above that remount; the effect below drops it when the
  // page is left.
  const [logsFilter, setLogsFilter] = useState('')
  // Raised on every page change: the new page's h1 takes the focus, without
  // scrolling when the page is restored to a kept position (17 U17d).
  const [focus, setFocus] = useState({ n: 0, keep: false })
  // The scroll position of each history entry left, by its key (17 U17d).
  // Memory only: a reload loses them and Sign out clears them.
  const positions = useRef(new Map<string, number>())
  // Positions are kept only while a session is open: a hashchange of Sign out
  // or of a 401 must not store the page left (17 U17d). Set where the session
  // starts and ends, so the next hashchange reads it at once.
  const keepsPositions = useRef(false)
  // The key of the entry the page is at, and the position its arrival restores.
  const entryKey = useRef<string | null>(currentEntryKey())
  const restoreAt = useRef<number | undefined>(undefined)
  // The position a restoring is holding right now, if any: a page left while
  // it holds keeps this, not the clamped scrollY (17 U17d).
  const holdY = useRef<number | null>(null)
  const [menuOpen, setMenuOpen] = useState(false)
  // The page holds unsaved changes, from whichever section of it has them:
  // the Server form, the model profile, the instance's tags (12 T1.13).
  const [dirty, setDirty] = useState(false)
  // The session ended and the sign-in page says why: see `Notice`. The ref is
  // the word as it stands right now, so several reads answering 401 at once
  // say it once and move the focus once (S1b.1).
  const [notice, setNotice] = useState<Notice>('none')
  const told = useRef<Notice>('none')
  // Leaving asked about: where to (none: Sign out) and what to give the
  // focus back to (the link or control that asked, or what had it when the
  // browser moved the address).
  const [leaving, setLeaving] = useState<{
    href?: string
    opener: HTMLElement
  } | null>(null)
  // The web UI moved to a new address (brief 57 WA.7, NS5d; 66b BW.4): the
  // app's terminal state, owned by the app and not the page, nothing brings
  // the app back but a reload (ARCHITECTURE.md 13f decision 4). `url` is the
  // answer's (null when the answer has none), `command` the way back the
  // panel names: the saved bind and port as a command's template and its
  // arguments, null when the saved row holds no command. From the 200 on the
  // app sends no request and listens to no sign-out (WA.8).
  const [moved, setMoved] = useState<{
    url: string | null
    command: MovedCommand | null
  } | null>(null)
  // The moved state as it stands right now, for the stable `signedOut` below.
  const movedNow = useRef(false)
  // The hash the app asked for: its hashchange passes the guard of 38b.
  const going = useRef<string | null>(null)
  // The one read of /api/instances the nav and the pages share.
  const [store] = useState(instancesStore)
  // The name of every instance of that list, for a page that names an instance
  // it did not read (16 17f.4).
  const nameOf = useInstanceNames(store)
  // The app's instance list read again: a restart sent from a page's offer
  // moves the state the nav and the Overview show (16 17d.2a).
  const readInstances = useCallback(() => {
    void store.fresh()
  }, [store])
  // The host's name, from the one read of /api/node a session brings
  // (fe/briefs/13-node-about.md, 13 N.3): the nav's instance group and the
  // Overview's heading. null while the read is open and after any failure,
  // when both keep the words of today. That read never signs anybody out: a
  // sign-out from the shell could drop the page's unsaved edits.
  // Whose session the read was made for: a sign-in in a page's dialog as the
  // same user keeps it, another user's is a new one (13 N.3).
  const hostSeen = useRef<string | null>(null)
  // The user of the session on screen right now: the read compares this when it
  // lands, so a re-run of the effect for the same user (StrictMode, a sign-in in
  // a page's dialog) drops nothing of the read already on its way, and a session
  // that moved to another user does drop the older read (13 N.3).
  const hostNow = useRef<string | null>(null)
  // The address the app is at. For a signed-in visitor `#/sign-in` IS `#/`
  // (S1a.10), so the route, the page and the nav all read the alias as the
  // Overview, and the bar follows in the effect below. The page's identity is
  // this address, so the Overview the visitor is reading stays mounted while
  // the bar moves.
  const at = session && hash === '#/sign-in' ? '#/' : hash
  const route = parseRoute(at)
  // The names of the profiles the lists show (28 V2a.1): read at sign-in and on
  // each page change. The moved web UI sends no request any more (brief 57
  // WA.8), so the read stops with the moved state.
  const names = useNamesStore(
    session !== null && session !== undefined && moved === null,
    at,
  )
  // The engines the node runs (brief 98.1): read at sign-in, and by Read again.
  const engines = useEnginesStore(
    session !== null && session !== undefined && moved === null,
  )

  // The logs filter is dropped when the page is left (71 LG.16): a picker
  // change keeps the page 'logs', so the text outlives that remount, and any
  // other page drops it, so the next arrival at the logs starts empty. The
  // adjustment is made during render, the derived-state pattern the log screen
  // uses for its own tail state, and the empty guard lets it settle.
  if (route.page !== 'logs' && logsFilter !== '') setLogsFilter('')

  // The address in the bar when the app opens: an old bookmark is rewritten
  // before any page reads (5b.8). The route already reads the rewritten one.
  useEffect(() => {
    rewriteLegacy(window.location.hash)
    // The browser must not scroll before the hashchange (17 U17d): only on an
    // entry, where the position can be kept.
    if (currentEntryKey() !== null) history.scrollRestoration = 'manual'
  }, [])

  // The position a page arrival restores, held until another arrival or a
  // reader's input ends it (17 U17d): the effect's cleanup ends it.
  useEffect(() => {
    const y = restoreAt.current
    restoreAt.current = undefined
    if (y === undefined) return
    holdY.current = y
    return holdScroll(y, () => {
      holdY.current = null
    })
  }, [hash])

  useEffect(() => {
    let live = true
    readSession().then((s) => {
      if (live) {
        setSession(s)
        keepsPositions.current = s !== null
      }
    })
    return () => {
      live = false
    }
  }, [])

  /**
   * The host of the session that just started, read once for it (13 N.3): no
   * read while the session is being read and none signed out, none for a page
   * change, and none again for the user a page's dialog signed in as. The name
   * carries the user it was read for, so a session that is not that one reads
   * the fallback words; Sign out takes the name with the session, so the next
   * one, of the same user or not, reads the words of today until it answers.
   * The read is GET /api/version (18 AN.15), which answers with no manager:
   * the label stops waiting for it. A reply with no name, of any kind, signs
   * nobody out and leaves the words of today.
   */
  const [hostFor, setHostFor] = useState<{ user: string; name: string } | null>(
    null,
  )
  useEffect(() => {
    const user = session?.user ?? null
    hostNow.current = user
    if (user === null) {
      // No session to read for: the guard goes, so the next sign-in reads
      // again, even as the same user (13 N.3: a sign-out and a sign-in is a
      // new session). The name itself goes with `signedOut`.
      hostSeen.current = null
      return
    }
    if (hostSeen.current === user) return
    hostSeen.current = user
    readVersionInfo().then(({ info }) => {
      if (hostNow.current !== user) return
      setHostFor(
        info === null || info.name === null ? null : { user, name: info.name },
      )
    })
  }, [session])
  const host = hostFor && session?.user === hostFor.user ? hostFor.name : null

  /**
   * The gateway's installed state, from the one read of /api/gateway/enabled
   * a session brings (fe/briefs/62-gateway-menu-entry.md, 62 GE.1): the
   * Gateway entry under the node's name is in the nav only on a node that
   * has one (fe/briefs/78-gateway-under-node.md, 78 GN.1).
   * The host read's rule (13 N.3): read when a session starts, not on a page
   * change, again after a sign-out and sign-in, and none again for the user a
   * page's dialog signed in as. The read never signs anybody out and moves no
   * focus, whatever it answers (a 401 or 403 is left to the next page read,
   * as the host read does); a reply of a session no longer current is dropped,
   * and a failure shows the entry (readGatewayInstalled).
   */
  const gatewaySeen = useRef<string | null>(null)
  const gatewayNow = useRef<string | null>(null)
  const [gatewayFor, setGatewayFor] = useState<{
    user: string
    show: boolean
  } | null>(null)
  useEffect(() => {
    const user = session?.user ?? null
    gatewayNow.current = user
    if (user === null) {
      // No session to read for: the guard goes, so the next sign-in reads
      // again, even as the same user (13 N.3, as the host read).
      gatewaySeen.current = null
      return
    }
    if (gatewaySeen.current === user) return
    gatewaySeen.current = user
    readGatewayInstalled().then((show) => {
      if (gatewayNow.current !== user) return
      setGatewayFor({ user, show })
    })
  }, [session])
  // The entry is in the nav once the read answered for the session on screen:
  // absent while the read is pending, and when it answered installed false.
  // The answer as a page reads it (71 LG.4, the picker's Gateway link): null
  // while the read is pending.
  const gatewayAnswer: boolean | null =
    gatewayFor !== null && session?.user === gatewayFor.user
      ? gatewayFor.show
      : null
  const gatewayShown = gatewayAnswer === true

  /**
   * Stable: the sign-in page stops saying anything about a session. A new
   * address and a sign-in both start a page with nothing to explain (S1b.3:
   * the notice goes at the next address change and at a successful sign-in).
   */
  const forgetNotice = useCallback(() => {
    told.current = 'none'
    setNotice('none')
  }, [])

  /**
   * `#/sign-in` is an alias of `#/` for a signed-in visitor (09 S1a.9, S1a.10):
   * the bar becomes `#/` by replaceState, which adds no history entry and
   * fires no hashchange of its own, so Back leaves the place the visitor came
   * from and never meets a sign-in page. This is the direct load: the route
   * already reads the alias as the Overview (the `at` above), and this moves
   * the bar and gives the focus to the Overview reached (S1a.10). A typed
   * address, Back and Forward pass in the hashchange handler below, a sign-in
   * answered at the alias in `signedIn`.
   */
  useEffect(() => {
    if (!session || hash !== '#/sign-in') return
    replaceTo('#/')
    document.getElementById('page-heading')?.focus()
  }, [hash, session])

  /**
   * A navigation the app asked for: it is not one to ask about (38d). The
   * token goes only when the address really moved: a hash equal to the one
   * shown fires no hashchange, and a token left there would pass a later Back
   * to it through the guard. It holds what the browser reads back, an encoded
   * hash coming back normalised.
   */
  const go = (href: string) => {
    const before = window.location.hash
    window.location.hash = href
    const after = window.location.hash
    if (after !== before) going.current = after
  }

  useEffect(() => {
    const onHash = () => {
      // An old bookmark arrived (typed, or Back to one): the bar is rewritten
      // first, and everything below reads the rewritten address, so the leave
      // guard asks about the page the address stands for (5b.9).
      const asked = rewriteLegacy(window.location.hash)
      // Signed in, `#/sign-in` is an alias of `#/` (09 S1a.10): the guard
      // asks about the Overview, the bar is rewritten to it, and it is the
      // page that shows.
      const next = session && asked === '#/sign-in' ? '#/' : asked
      const aliased = next !== asked
      if (next === hash) {
        // The address already shown is no navigation (05b's 5b.13): the
        // rewrite of the old bookmark is all that happens, clean or dirty
        // alike. No focus move, no title, no read, the menu left as it is,
        // the guard not asked, a "session ended" sign-in text kept: the user
        // did not leave, and a focus move would take someone typing away
        // from their place (2.4.3, 3.2.1, 3.2.2). A token for this address is
        // spent here, so no later navigation to it passes the guard. The
        // alias is the one arrival that moves the focus: it asks for the page
        // and the bar has to say so (S1a.10).
        if (going.current === next) going.current = null
        if (aliased) {
          replaceTo(next)
          setFocus((f) => ({ n: f.n + 1, keep: false }))
        }
        // The entry the bookmark arrived as is the one this page leaves, so
        // Back to it finds the position (32 L2.1).
        entryKey.current = currentEntryKey()
        return
      }
      if (going.current === next) going.current = null
      else if (dirty) {
        // The browser moved the address (Back, Forward, a hash typed in the
        // address bar) while the form has edits, and a hashchange cannot be
        // held back: the address goes back (replaceState fires none of its
        // own), the page stays with its edits, and 38's dialog asks. The
        // focus the page had is kept for Keep editing (38c); a second change
        // retargets the dialog that is already open (38g).
        history.replaceState(
          null,
          '',
          `${window.location.pathname}${window.location.search}${hash}`,
        )
        // The browser is on the entry Back went to; the page shown is still
        // the one left, now under that entry (17 U17d).
        entryKey.current = currentEntryKey()
        setLeaving((l) => ({
          href: next,
          // Nothing focused, the body or a null activeElement (the spec
          // allows it): keep() gives the focus back to the page's h1.
          opener:
            l?.opener ??
            (document.activeElement as HTMLElement | null) ??
            document.body,
        }))
        return
      }
      // The page left keeps its position under its entry; a page with edits
      // keeps none, and forgets the one it had (17 U17d.6). A hold still on
      // keeps the position it is holding, not the clamped scrollY.
      const kept = keepsPositions.current
      if (entryKey.current !== null) {
        if (dirty) positions.current.delete(entryKey.current)
        else if (kept) {
          positions.current.set(
            entryKey.current,
            holdY.current ?? window.scrollY,
          )
        }
      }
      entryKey.current = currentEntryKey()
      const restore =
        !kept || entryKey.current === null
          ? undefined
          : positions.current.get(entryKey.current)
      restoreAt.current = restore
      if (entryKey.current !== null) history.scrollRestoration = 'manual'
      setHash(next)
      // The alias asks for the Overview and the bar has to say so (S1a.10).
      if (aliased) replaceTo(next)
      forgetNotice()
      setFocus((f) => ({ n: f.n + 1, keep: restore !== undefined }))
      setMenuOpen(false)
    }
    window.addEventListener('hashchange', onHash)
    return () => window.removeEventListener('hashchange', onHash)
  }, [dirty, forgetNotice, hash, session])

  const signedIn = (s: Session) => {
    setSession(s)
    keepsPositions.current = true
    forgetNotice()
    // The kept filter belongs to the one who typed it: another user starts
    // empty (62a).
    if (filter !== null && filter.owner !== s.user) setFilter(null)
    setFocus((f) => ({ n: f.n + 1, keep: false }))
    // Signed in at `#/sign-in`: the address and the route move in this one
    // update (S1a.9), so the Overview mounts once at `#/` and its h1 takes the
    // focus; the alias effect sees the moved hash and does nothing.
    if (hash === '#/sign-in') {
      replaceTo('#/')
      setHash('#/')
    }
  }

  /**
   * A sign-in in a page's dialog: the page stays only for the same user;
   * otherwise the page's h1 takes the focus.
   */
  const renewed = (s: Session) => {
    const kept = session?.user === s.user
    setSession(s)
    keepsPositions.current = true
    if (!kept) {
      setFilter(null)
      setFocus((f) => ({ n: f.n + 1, keep: false }))
    }
    return kept
  }

  /**
   * Stable: the pages sign the app out when a read is refused, and Sign out
   * ends the visitor's own session. `reason` says what the sign-in page tells:
   * a read that answered 401, a read the manager refused, or nothing when the
   * visitor signed out themselves (09 S1b.3). The word of a kind is told once,
   * so the reads of one page that all answer 401 move the focus once, and the
   * revoked word wins over the ended one (S1b.5).
   */
  const signedOut = useCallback((reason: SignedOut) => {
    // The web UI moved: the app stopped listening to sign-outs (brief 57
    // WA.8), a reply landing from a request sent before the 200 changes
    // nothing, the panel stays.
    if (movedNow.current) return
    if (reason === 'sign-out') {
      told.current = 'none'
      setNotice('none')
    } else if (
      reason === 'revoked'
        ? told.current !== 'revoked'
        : told.current === 'none'
    ) {
      told.current = reason
      setNotice(reason)
    } else {
      // Nothing new to say: the sign-in page is already there, with the focus
      // on its h1.
      return
    }
    setSession(null)
    // The host name belongs to the session that ended: the sign-in page has no
    // nav, and the next session reads again (13 N.3).
    setHostFor(null)
    // The gateway's entry belongs to the session that ended the same way
    // (62 GE.1): the next session reads again before the entry shows.
    setGatewayFor(null)
    positions.current.clear()
    keepsPositions.current = false
    setFocus((f) => ({ n: f.n + 1, keep: false }))
  }, [])

  /** The 200 that moved the web UI (brief 57 WA.7): the app takes the page,
   * the nav, the Menu button and the session bar go, and from now on the app
   * sends no request and hears no sign-out (WA.8). The unsaved changes go
   * with the page: the leave guard is off (WA.8). */
  const onMoved = useCallback(
    (url: string | null, command: MovedCommand | null) => {
      movedNow.current = true
      setMoved({ url, command })
      setDirty(false)
      setLeaving(null)
      setMenuOpen(false)
    },
    [],
  )

  // Escape on the Menu button or in the open nav closes it, focus on the button.
  const closeOnEscape = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && menuOpen) {
      setMenuOpen(false)
      document.getElementById('menu-button')?.focus()
    }
  }

  const leave = async () => {
    await signOut()
    // Sign out empties the kept filter and the kept sort: the next sign-in may
    // be someone else.
    setFilter(null)
    setSort(null)
    signedOut('sign-out')
    go('#/')
  }

  /** The list's filter field typed: the text belongs to the signed-in user. */
  const typedFilter = (text: string) =>
    setFilter({ owner: session?.user ?? '', text })

  /** A click on `link` while dirty asks first; true when it was held back. */
  const held = (e: MouseEvent, link: HTMLAnchorElement) => {
    const href = link.getAttribute('href') ?? ''
    if (!dirty || href === window.location.hash) return false
    e.preventDefault()
    setLeaving({ href, opener: link })
    return true
  }

  const signOutClicked = (e: MouseEvent<HTMLButtonElement>) => {
    if (dirty) setLeaving({ opener: e.currentTarget })
    else void leave()
  }

  /** Keep editing: the dialog goes, the focus back on what opened it. With
   * nothing of the page focused (the browser's address bar), its h1 (38c). */
  const keep = () => {
    const opener = leaving?.opener
    flushSync(() => setLeaving(null))
    const gone =
      opener === undefined || !opener.isConnected || opener === document.body
    if (gone) {
      document.getElementById('page-heading')?.focus()
    } else {
      opener.focus()
    }
  }

  /** Discard changes: on where the click led. */
  const discard = () => {
    const href = leaving?.href
    setLeaving(null)
    if (href === undefined) void leave()
    else go(href)
  }

  return (
    <FocusRequest.Provider value={focus}>
      <a
        className="skip-link"
        href="#main"
        onClick={(e) => {
          e.preventDefault()
          document.getElementById('main')?.focus()
        }}
      >
        {t('skip-to-content')}
      </a>
      <header className="banner">
        <a
          className="app-name"
          href="#/"
          onClick={(e) => held(e, e.currentTarget)}
        >
          <Mark />
          {t('app-name')}
        </a>
        <div className="banner-tools">
          {/* The moved web UI (brief 57 WA.7): no Menu button, no session bar,
              the panel is all there is to reach. */}
          {session && moved === null && (
            <button
              id="menu-button"
              type="button"
              className="menu-button secondary"
              aria-expanded={menuOpen}
              aria-controls="nav"
              onClick={() => setMenuOpen((o) => !o)}
              onKeyDown={closeOnEscape}
            >
              <Icon name="menu" />
              {t('nav-menu')}
            </button>
          )}
          <ThemeSwitch />
          {moved === null && (
            <SessionBar session={session} onSignOut={signOutClicked} />
          )}
        </div>
      </header>
      <div className="layout">
        {/* The moved web UI (brief 57 WA.7): the nav is gone, main spans the
            row as when signed out (.layout > main:only-child). */}
        {session && moved === null && (
          <nav
            id="nav"
            className={menuOpen ? 'nav open' : 'nav'}
            aria-label={t('nav-label')}
            onClick={(e) => {
              const link = (e.target as Element).closest('a')
              if (link && !held(e, link)) setMenuOpen(false)
            }}
            onKeyDown={closeOnEscape}
          >
            <ul>
              <li>
                <a
                  href="#/"
                  aria-current={route.page === 'overview' ? 'page' : undefined}
                >
                  <Icon name="house" />
                  {t('nav-overview')}
                </a>
              </li>
            </ul>
            <p id="nav-nodes" className="nav-label">
              {t('nav-nodes')}
            </p>
            <ul aria-labelledby="nav-nodes">
              <NavHost
                key={session.user}
                route={route}
                store={store}
                host={host}
                gatewayShown={gatewayShown}
              />
            </ul>
            <p id="nav-profiles" className="nav-label">
              {t('nav-profiles')}
            </p>
            <ul aria-labelledby="nav-profiles">
              <li>
                {/* An instance profile composes the server and the model
                    profiles, so its entry leads the group (brief 26, 26.1). Its
                    page belongs to the list without being it, so the list is its
                    current item, as the two below do (16 17a.2, 02-models.md
                    2d.64). */}
                <a
                  href="#/profiles/instance"
                  aria-current={
                    route.page === 'instance-profiles'
                      ? 'page'
                      : route.page === 'instance-profile'
                        ? 'true'
                        : undefined
                  }
                >
                  <Icon name="box" />
                  {t('nav-instance-profiles')}
                </a>
              </li>
              <li>
                {/* The server profile page belongs to the list without being it,
                    so the list is its current item, not its current page, as
                    Model profiles does (16 17a.2, 02-models.md 2d.64). */}
                <a
                  href="#/profiles/server"
                  aria-current={
                    route.page === 'server-profiles'
                      ? 'page'
                      : route.page === 'server-profile'
                        ? 'true'
                        : undefined
                  }
                >
                  <Icon name="server" />
                  {t('nav-server-profiles')}
                </a>
              </li>
              <li>
                {/* The model profile page belongs to the list without being it,
                    so the list is its current item, not its current page
                    (02-models.md, 2d.64). */}
                <a
                  href="#/profiles/model"
                  aria-current={
                    route.page === 'model-profiles'
                      ? 'page'
                      : route.page === 'model-profile'
                        ? 'true'
                        : undefined
                  }
                >
                  <Icon name="layers" />
                  {t('nav-model-profiles')}
                </a>
              </li>
            </ul>
            <p id="nav-settings" className="nav-label">
              {t('nav-settings')}
            </p>
            <ul aria-labelledby="nav-settings">
              <li>
                <a
                  href="#/settings/network"
                  aria-current={
                    route.page === 'settings-network' ? 'page' : undefined
                  }
                >
                  <Icon name="network" />
                  {t('nav-settings-network')}
                </a>
              </li>
              <li>
                <a
                  href="#/settings/system"
                  aria-current={
                    route.page === 'settings-system' ? 'page' : undefined
                  }
                >
                  <Icon name="hard-drive" />
                  {t('nav-settings-system')}
                </a>
              </li>
            </ul>
            {/* The nav's last entries, in a list of its own with no label of
                its own: one place, not a group of many (13 N.6, 20 N.9: the
                node page is reached from the Nodes group, About stays last).
                The logs are the node's, not a profile's or a setting's, and
                an administrator goes to them from anywhere (71 LG.2). */}
            <ul>
              <li>
                {/* Each log is the Logs page, so every #/logs route makes this
                    the current entry (71 LG.2). */}
                <a
                  href="#/logs"
                  aria-current={route.page === 'logs' ? 'page' : undefined}
                >
                  <Icon name="scroll-text" />
                  {t('nav-logs')}
                </a>
              </li>
              <li>
                <a
                  href="#/about"
                  aria-current={route.page === 'about' ? 'page' : undefined}
                >
                  <Icon name="info" />
                  {t('nav-about')}
                </a>
              </li>
            </ul>
          </nav>
        )}
        <main id="main" tabIndex={-1}>
          {moved !== null ? (
            // The web UI moved (brief 57 WA.7): the panel is main's only
            // content, and nothing brings the app back but a reload.
            <MovedPanel url={moved.url} command={moved.command} />
          ) : session === null ? (
            // Signed out, the sign-in page is the whole of main at every hash
            // (09 S1a.1), and it is ONE page: the hash moving keeps the form
            // and its h1 in place, so the focus an in-app arrival asks for
            // stays on the heading the visitor is reading. The notice says why
            // only where the visitor asked for a page of their own (S1a.7).
            <SignIn
              required={route.page !== 'overview' && route.page !== 'sign-in'}
              revoked={notice === 'revoked'}
              ended={notice === 'ended'}
              onSignedIn={signedIn}
            />
          ) : (
            <NamesContext.Provider value={names}>
              <EnginesContext.Provider value={engines}>
                <Page
                  key={at}
                  route={route}
                  store={store}
                  session={session}
                  host={host}
                  nameOf={nameOf}
                  onInstances={readInstances}
                  filterText={filter?.text ?? ''}
                  onFilterText={typedFilter}
                  sort={sort}
                  onSort={setSort}
                  onSignedOut={signedOut}
                  onRenewed={renewed}
                  onDirty={setDirty}
                  onMoved={onMoved}
                  gatewayInstalled={gatewayAnswer}
                  logsFilterText={logsFilter}
                  onLogsFilterText={setLogsFilter}
                />
              </EnginesContext.Provider>
            </NamesContext.Provider>
          )}
        </main>
      </div>
      {leaving !== null && <DiscardDialog onKeep={keep} onDiscard={discard} />}
    </FocusRequest.Provider>
  )
}

/** The banner's end: the user and Sign out. Signed out or pending it is
 * nothing: the page is the sign-in form, so a link to it would be one more
 * Tab stop pointing at where the focus already is (09 S1a.4). */
function SessionBar({
  session,
  onSignOut,
}: {
  session: Session | null | undefined
  onSignOut: (e: MouseEvent<HTMLButtonElement>) => void
}) {
  if (!session) {
    return null
  }
  return (
    <div className="session">
      <span>{t('session-signed-in-as', session.user)}</span>
      <button type="button" className="secondary" onClick={onSignOut}>
        <Icon name="log-out" />
        {t('session-sign-out')}
      </button>
    </div>
  )
}

/** The moved panel (brief 57 WA.7, NS5d; 66b BW.4): the web UI's address moved,
 * the service restarts at a new one and this page stops answering. The app owns
 * it and nothing brings it back but a reload (ARCHITECTURE.md 13f decision
 * 4); from here on the app sends no request (WA.8). The heading takes the
 * focus once on arrival; the link is the answer's url, in the same tab, and
 * the command is the way back: the saved bind and port as a command. The panel
 * is the sign-in panel's surface, capped and centred as the sign-in page is
 * (WA.12 review D2). */
function MovedPanel({
  url,
  command,
}: {
  /** The new address, the answer's url, null when the answer has none: the
   * link is left out then, the rest shows. The link is drawn only for an http
   * or an https url (WA.7 review S1): a url of another scheme is no link, and
   * the question's url does not take its place. */
  url: string | null
  /** The way back the panel names: the saved bind and port as a command's
   * template and its arguments. Null when the saved row holds no command: the
   * way-back line and the command are then not rendered at all (WA.7 review
   * S2). */
  command: MovedCommand | null
}) {
  useEffect(() => {
    document.getElementById('moved-heading')?.focus()
  }, [])
  // The link is drawn only for an http or an https url (WA.7 review S1): the
  // answer's url is what the manager sends, and a url of another scheme is
  // never drawn as a link.
  const link =
    url !== null && (url.startsWith('http://') || url.startsWith('https://'))
      ? url
      : null
  return (
    <section
      id="moved"
      className="signin-panel moved-panel"
      aria-labelledby="moved-heading"
    >
      <h1 id="moved-heading" tabIndex={-1}>
        {t('settings-web-moved-title')}
      </h1>
      <p>{t('settings-web-moved-text')}</p>
      {link !== null && (
        <p>
          <a id="moved-link" className="mono moved-wrap" href={link}>
            {link}
          </a>
        </p>
      )}
      {command !== null && (
        <>
          <p>{t('settings-web-moved-back')}</p>
          <code id="moved-command" className="mono moved-wrap">
            <CommandText template={command.template} arg={command.args} />
          </code>
        </>
      )}
    </section>
  )
}

/**
 * The one host of the Nodes group, the `li` of its list: the host's name, as
 * the link to the node page (brief 34, NL.1 to NL.5), and under it the host's
 * list (20 N.5, N.7), with the Gateway entry first when the node has a gateway
 * (brief 78, 78 GN.1) and one link per instance of the latest list a read gave
 * since the session started. The link is always there (NL.4), so the node page
 * is never out of reach; the list is drawn when it has an instance or the
 * gateway is shown, and absent with neither.
 */
function NavHost({
  route,
  store,
  host,
  gatewayShown,
}: {
  route: Route
  store: InstancesStore
  /** The host's name, from the shell's one read (fe/briefs/13-node-about.md,
   * 13 N.4, and fe/briefs/20-nodes-menu.md, 20 N.4): it names the host's list.
   * null before the answer and after a failure, when `nav-this-node` stands. */
  host: string | null
  /** The gateway is installed on the node, or its read failed (62 GE.2, GE.3):
   * the Gateway entry leads the host's list only then. */
  gatewayShown: boolean
}) {
  const [instances, setInstances] = useState<Instance[]>([])

  useEffect(() => {
    const unwatch = store.watch((a) => {
      if (Array.isArray(a)) setInstances(a)
    })
    void store.read()
    return unwatch
  }, [store])

  return (
    <li>
      <a
        id="nav-host"
        href="#/node"
        aria-current={route.page === 'node' ? 'page' : undefined}
      >
        <Icon name="computer" />
        <span className="nav-instance" title={host ?? t('nav-this-node')}>
          {host ?? t('nav-this-node')}
        </span>
      </a>
      {(gatewayShown || instances.length > 0) && (
        <ul aria-labelledby="nav-host">
          {gatewayShown && (
            /* The Gateway entry leads the node's nested list, above the
               instances (78 GN.1): the gateway is a service of the node as a
               whole, the instances are its engines. */
            <li>
              <a
                href="#/settings/gateway"
                aria-current={
                  route.page === 'settings-gateway' ? 'page' : undefined
                }
              >
                <Icon name="waypoints" />
                {t('nav-node-gateway')}
              </a>
            </li>
          )}
          {instances.map((i) => (
            <li key={i.id}>
              <a
                href={instanceHref(i.id)}
                aria-current={
                  route.page === 'instance' && route.id === i.id
                    ? 'page'
                    : undefined
                }
              >
                <Icon name="box" />
                {/* The name alone (16 17f.2, closing 20 N.5's decision 5): the
                  label, the engine and the port, or the id. No server profile
                  and no id run: two unlabelled instances on one port read
                  alike, and their pages tell them apart. */}
                <span className="nav-instance" title={instanceName(i)}>
                  {instanceName(i)}
                </span>
              </a>
            </li>
          ))}
        </ul>
      )}
    </li>
  )
}

/** The page of the route, the sign-in form in place of a protected one. */
function Page({
  route,
  store,
  session,
  host,
  nameOf,
  onInstances,
  filterText,
  onFilterText,
  sort,
  onSort,
  onSignedOut,
  onRenewed,
  onDirty,
  onMoved,
  gatewayInstalled,
  logsFilterText,
  onLogsFilterText,
}: {
  route: Route
  store: InstancesStore
  session: Session | undefined
  /** The host's name the shell read once for this session (13 N.3, N.5). */
  host: string | null
  /** The name of an instance by its id, from the app's list (16 17f.4):
   *  `instance-unnamed` for one the list does not have. */
  nameOf: NameOf
  /** The app's instance list read again (16 17d.2a). */
  onInstances: () => void
  filterText: string
  onFilterText: (text: string) => void
  /** The Model profiles list's sort, kept for the tab's life (U17c). */
  sort: Sort | null
  onSort: (sort: Sort | null) => void
  onSignedOut: (reason: SignedOut) => void
  onRenewed: (session: Session) => boolean
  onDirty: (dirty: boolean) => void
  /** The web UI's address moved (brief 57 WA.7, 66b BW.4): the app shows the
   * moved panel with the answer's url and the way back, and takes the page. */
  onMoved: (url: string | null, command: MovedCommand | null) => void
  /** The gateway's installed state from the shell's one read (71 LG.4): null
   * while that read is pending. */
  gatewayInstalled: boolean | null
  /** The logs filter text, kept for the logs page's life (71 LG.16): the log
   * screen is keyed by the address, so a picker change remounts it. */
  logsFilterText: string
  onLogsFilterText: (text: string) => void
}) {
  if (session === undefined) {
    // The boot skeleton (17a.4): the heading line and two cards, the shape of
    // the page the session read brings.
    return (
      <Loading
        text={t('loading')}
        shape={
          <>
            <Line />
            <Box />
            <Box />
          </>
        }
      />
    )
  }
  if (route.page === 'overview' || route.page === 'sign-in') {
    // Signed in, #/sign-in is an alias of #/ (09 S1a.10); the alias effect
    // follows with the address.
    return (
      <Overview
        store={store}
        host={host}
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
      />
    )
  }
  if (route.page === 'not-found') {
    return <NotFound />
  }
  if (route.page === 'model-profiles') {
    return (
      <ModelProfiles
        filterText={filterText}
        onFilterText={onFilterText}
        sort={sort}
        onSort={onSort}
        nameOf={nameOf}
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
      />
    )
  }
  if (route.page === 'model-profile') {
    return (
      <ModelProfilePage
        id={route.id}
        store={store}
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
        onDirty={onDirty}
        nameOf={nameOf}
        onInstances={onInstances}
      />
    )
  }
  if (route.page === 'server-profiles') {
    // The pool, read again at every arrival (16 17a.3), and the create form of
    // 17b, whose sign-in dialog renews the session.
    return <ServerProfiles onSignedOut={onSignedOut} onRenewed={onRenewed} />
  }
  if (route.page === 'server-profile') {
    // One profile: its "Used by" fact and the Server form (16 17a.5).
    return (
      <ServerProfilePage
        id={route.id}
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
        onDirty={onDirty}
        nameOf={nameOf}
        onInstances={onInstances}
      />
    )
  }
  if (route.page === 'instance-profiles') {
    // The instance profile pool, read at every arrival, with the create form
    // of 26.4.
    return (
      <InstanceProfiles
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
        nameOf={nameOf}
      />
    )
  }
  if (route.page === 'instance-profile') {
    // One profile: its head of 26.5, where a create of 26.4 lands, and the two
    // sections of 26.6 and 26.7 that read and write the profile.
    return (
      <InstanceProfilePage
        id={route.id}
        nameOf={nameOf}
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
      />
    )
  }
  if (route.page === 'instance-profile-model') {
    // One model's placement entry of 26.9 to 26.12: the cards of the entry,
    // saved to the entry's own route.
    return (
      <InstanceProfileModelEntry
        id={route.id}
        model={route.model}
        nameOf={nameOf}
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
        onDirty={onDirty}
        onInstances={onInstances}
        store={store}
      />
    )
  }
  if (route.page === 'node') {
    // What is installed on this host, read again at every arrival (18 AN.5).
    return <NodePage onSignedOut={onSignedOut} host={host} />
  }
  if (route.page === 'settings-network') {
    // The node's network settings, read at every arrival (brief 36, NS3.4);
    // the two sections that save report their unsaved changes and their
    // sign-in dialog renews the session (brief 55); the web UI's section
    // hands its 200 to the app (brief 57 WA.7).
    return (
      <SettingsNetwork
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
        onDirty={onDirty}
        onMoved={onMoved}
      />
    )
  }
  if (route.page === 'settings-system') {
    // The node's models folder, read at every arrival (brief 36, NS3b.3); the
    // section that saves reports its unsaved changes and its sign-in dialog
    // renews the session (brief 65 NS6c.3).
    return (
      <SettingsSystem
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
        onDirty={onDirty}
      />
    )
  }
  if (route.page === 'settings-gateway') {
    // The gateway's state and address, read at every arrival (brief 36, NS3b.3);
    // the Address and limits section reports its unsaved changes and its
    // sign-in dialog renews the session (brief 68 GQ.1, GQ.5).
    return (
      <SettingsGateway
        store={store}
        onSignedOut={onSignedOut}
        onRenewed={onRenewed}
        onDirty={onDirty}
      />
    )
  }
  if (route.page === 'logs') {
    // The log screen (brief 71, LG.1 to LG.12): the route's rest is the log,
    // null for the bare #/logs the screen rewrites in place. The tail's 401
    // and 403 end the session as they do on every page (71 LG.11).
    return (
      <LogScreen
        log={route.log}
        store={store}
        gatewayInstalled={gatewayInstalled}
        filterText={logsFilterText}
        onFilterText={onLogsFilterText}
        onSignedOut={onSignedOut}
      />
    )
  }
  if (route.page === 'about') {
    // The versions of this host, read again at every arrival (13 N.7).
    return <About onSignedOut={onSignedOut} />
  }
  return (
    <InstancePage
      id={route.id}
      store={store}
      onSignedOut={onSignedOut}
      onRenewed={onRenewed}
      onDirty={onDirty}
      gatewayInstalled={gatewayInstalled}
    />
  )
}
