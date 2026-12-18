// fe/src/HearthIcons.test.tsx
// H8a, the Lucide icons of the shell (fe/briefs/08-hearth-h8-icons.md), the DOM
// plane: H8a.1 the `Icon` component for every name of the brief's shapes block,
// H8a.2 the nav, H8a.3 the banner with the moon moved out of `ThemeSwitch.tsx`,
// H8a.8 the sweep over every `svg` of the shell, and with it the mark count of
// H8a.9. The stylesheet plane (H8a.4 to H8a.7) is in HearthH8a.test.ts.
//
// `Icon.tsx` exists (H8a.1 is written), so the module loads and every case
// runs. The import stays INSIDE the cases that need it, and the path stays in
// a variable: a module the bundler cannot analyse at transform time reds the
// cases alone, never the whole file, which is what names the criterion that is
// unmet if the component ever moves.
//
// Every icon is decorative, so no accessible name moves: the links and buttons
// are still found by the name the strings file gives them, and the names of the
// banner's tab order are the text, unchanged (H4.2, H5a.1). jsdom lays nothing
// out: the sizes and the alignment are read as declarations in the other file,
// and how it looks is the designer's UX pass.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { createElement, type ReactElement } from 'react'
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  before,
  en,
  fakeBff,
  isHidden,
  startAt,
  type BffOptions,
} from './test/bff.ts'

// ── The shapes of the brief's list, as data ───────────────────────────────
// Each entry is the children of the `svg`, in order: the tag and every
// attribute. The table is a hand-typed copy of the brief's shapes block
// (section 1), not parsed out of the brief: the brief is the source, and every
// path here was typed from it, so a typo in a path reds the case that compares
// it against the component.
type Shape = [tag: string, attrs: Record<string, string>]

const SHAPES: Record<string, Shape[]> = {
  // 20 N.5: every instance link of the host list. lucide-static 1.74.0
  // icons/box.svg.
  box: [
    [
      'path',
      {
        d: 'M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z',
      },
    ],
    ['path', { d: 'm3.3 7 8.7 5 8.7-5' }],
    ['path', { d: 'M12 22V12' }],
  ],
  // 20 N.4: the host label of the Nodes group. lucide-static 1.74.0
  // icons/computer.svg.
  computer: [
    ['path', { d: 'M12 18h6' }],
    ['path', { d: 'M6 18h.01' }],
    ['path', { d: 'M8 6h1' }],
    ['rect', { x: '2', y: '14', width: '20', height: '8', rx: '2' }],
    ['rect', { x: '4', y: '2', width: '16', height: '12', rx: '2' }],
  ],
  // The cpu entry left the shapes block with the Node info entry (34 NL.10).
  house: [
    ['path', { d: 'M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8' }],
    [
      'path',
      {
        d: 'M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',
      },
    ],
  ],
  layers: [
    [
      'path',
      {
        d: 'M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z',
      },
    ],
    [
      'path',
      {
        d: 'M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12',
      },
    ],
    [
      'path',
      {
        d: 'M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17',
      },
    ],
  ],
  // Brief 115 (CT115.4): the Strata mark of an Overview tile. lucide-static
  // 1.74.0 icons/mountain.svg.
  mountain: [['path', { d: 'm8 3 4 8 5-5 5 15H2L8 3z' }]],
  menu: [
    ['path', { d: 'M4 5h16' }],
    ['path', { d: 'M4 12h16' }],
    ['path', { d: 'M4 19h16' }],
  ],
  moon: [
    [
      'path',
      {
        d: 'M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401',
      },
    ],
  ],
  'log-out': [
    ['path', { d: 'm16 17 5-5-5-5' }],
    ['path', { d: 'M21 12H9' }],
    ['path', { d: 'M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4' }],
  ],
  play: [
    [
      'path',
      {
        d: 'M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z',
      },
    ],
  ],
  square: [['rect', { width: '18', height: '18', x: '3', y: '3', rx: '2' }]],
  'rotate-cw': [
    ['path', { d: 'M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8' }],
    ['path', { d: 'M21 3v5h-5' }],
  ],
  'chevron-left': [['path', { d: 'm15 18-6-6 6-6' }]],
  // In the map from H8a, for the chevrons of H10 and H11a: no placement yet.
  'chevron-down': [['path', { d: 'm6 9 6 6 6-6' }]],
  search: [
    ['path', { d: 'm21 21-4.34-4.34' }],
    ['circle', { cx: '11', cy: '11', r: '8' }],
  ],
  // 36 NS3.1: the Settings group's Network link. lucide-static 1.74.0
  // icons/network.svg.
  network: [
    ['rect', { x: '16', y: '16', width: '6', height: '6', rx: '1' }],
    ['rect', { x: '2', y: '16', width: '6', height: '6', rx: '1' }],
    ['rect', { x: '9', y: '2', width: '6', height: '6', rx: '1' }],
    ['path', { d: 'M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3' }],
    ['path', { d: 'M12 12V8' }],
  ],
  // 36 NS3b.1: the Settings group's System link. lucide-static 1.74.0
  // icons/hard-drive.svg.
  'hard-drive': [
    ['path', { d: 'M10 16h.01' }],
    [
      'path',
      {
        d: 'M2.212 11.577a2 2 0 0 0-.212.896V18a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-5.527a2 2 0 0 0-.212-.896L18.55 5.11A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z',
      },
    ],
    ['path', { d: 'M21.946 12.013H2.054' }],
    ['path', { d: 'M6 16h.01' }],
  ],
  // 36 NS3b.1: the Settings group's Gateway link. lucide-static 1.74.0
  // icons/waypoints.svg.
  waypoints: [
    ['path', { d: 'm10.586 5.414-5.172 5.172' }],
    ['path', { d: 'm18.586 13.414-5.172 5.172' }],
    ['path', { d: 'M6 12h12' }],
    ['circle', { cx: '12', cy: '20', r: '2' }],
    ['circle', { cx: '12', cy: '4', r: '2' }],
    ['circle', { cx: '20', cy: '12', r: '2' }],
    ['circle', { cx: '4', cy: '12', r: '2' }],
  ],
  info: [
    ['circle', { cx: '12', cy: '12', r: '10' }],
    ['path', { d: 'M12 16v-4' }],
    ['path', { d: 'M12 8h.01' }],
  ],
  'triangle-alert': [
    [
      'path',
      {
        d: 'm21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3',
      },
    ],
    ['path', { d: 'M12 9v4' }],
    ['path', { d: 'M12 17h.01' }],
  ],
  'lock-open': [
    ['rect', { width: '18', height: '11', x: '3', y: '11', rx: '2', ry: '2' }],
    ['path', { d: 'M7 11V7a5 5 0 0 1 9.9-1' }],
  ],
  'circle-alert': [
    ['circle', { cx: '12', cy: '12', r: '10' }],
    ['line', { x1: '12', x2: '12', y1: '8', y2: '12' }],
    ['line', { x1: '12', x2: '12.01', y1: '16', y2: '16' }],
  ],
  // Brief 16 (17a.2, decision 1): the Server profiles entry. lucide-static
  // 1.74.0 icons/server.svg.
  server: [
    ['rect', { width: '20', height: '8', x: '2', y: '2', rx: '2', ry: '2' }],
    ['rect', { width: '20', height: '8', x: '2', y: '14', rx: '2', ry: '2' }],
    ['line', { x1: '6', x2: '6.01', y1: '6', y2: '6' }],
    ['line', { x1: '6', x2: '6.01', y1: '18', y2: '18' }],
  ],
}

const NAMES = Object.keys(SHAPES)

// The eight attributes every icon carries (section 0). No `width`/`height` (CSS
// sizes it), no `title`, no label prop: every icon is decorative.
const ICON_ATTRS: Record<string, string> = {
  'aria-hidden': 'true',
  focusable: 'false',
  viewBox: '0 0 24 24',
  fill: 'none',
  stroke: 'currentColor',
  'stroke-width': '2',
  'stroke-linecap': 'round',
  'stroke-linejoin': 'round',
}

// Attributes an icon must NOT carry: a size of its own, a name of its own, a
// place in the tab order.
const BANNED = [
  'width',
  'height',
  'title',
  'aria-label',
  'aria-labelledby',
  'role',
  'tabindex',
]

/** The visible text of an element, spaces collapsed. */
function text(el: Element): string {
  return (el.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** `[tag, every attribute]` of an element: the shape of one child of an icon. */
function childOf(el: Element): Shape {
  return [
    el.tagName.toLowerCase(),
    Object.fromEntries([...el.attributes].map((a) => [a.name, a.value])),
  ]
}

/**
 * The component of the brief. `Icon.tsx` exists (H8a.1 is written), so the
 * import answers. Its path is kept in a variable, so the bundler cannot
 * analyse it at transform time: the module loads, and a case that needs it
 * reds on its own import, naming the module, if the component ever moves.
 *
 * `Icon`'s props name the `IconName` union, and a function of a union prop
 * is not assignable to one of a plain `string` prop, so the module is read
 * through this shape: the table above is data, and the cast is the tester's.
 */
type IconModule = { Icon: (props: { name: string }) => ReactElement }
const ICON_MODULE = './Icon.tsx'
const iconModule = async (): Promise<IconModule> =>
  (await import(ICON_MODULE)) as unknown as IconModule

/**
 * `host`'s first element child is the icon of `name`: an `svg.icon` with the
 * eight attributes, the shapes of the table, and no text of its own.
 */
function expectIcon(host: Element, name: string, why: string): void {
  const icon = host.children[0]
  expect(icon, `${why}: the host has a first element child`).toBeTruthy()
  expect(
    host.firstChild,
    `${why}: the icon is the host's FIRST child, text nodes included: the brief places the icon before the words it sits beside`,
  ).toBe(icon)
  expect(
    icon!.tagName.toLowerCase(),
    `${why}: the icon is an svg, and it is the FIRST child`,
  ).toBe('svg')
  expect(
    icon!.getAttribute('class'),
    `${why}: of the class the stylesheet sizes (.icon)`,
  ).toBe('icon')
  for (const [key, value] of Object.entries(ICON_ATTRS))
    expect(icon!.getAttribute(key), `${why}: the svg's ${key}`).toBe(value)
  expect(
    [...icon!.children].map(childOf),
    `${why}: the children of the brief's shapes block, in order`,
  ).toEqual(SHAPES[name])
  expect(text(icon!), `${why}: the icon draws, it holds no text`).toBe('')
}

/**
 * The focusable elements of `root` with the name they show, in DOM order (the
 * helper of HearthBanner.test.tsx, copied: a test file imports no other test
 * file). An `svg` with `aria-hidden` adds no text, so the names are the text.
 */
function tabNames(root: Element): string[] {
  return [
    ...root.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ]
    .filter(
      (el) =>
        !(el as HTMLButtonElement).disabled &&
        el.getAttribute('tabindex') !== '-1' &&
        !isHidden(el),
    )
    .map(text)
}

/** The shell on the overview with the fake bff of `options`. */
function openApp(options: BffOptions = {}): void {
  fakeBff(options)
  render(<App />)
}

/** The banner, once the session has settled. */
async function settledBanner(): Promise<HTMLElement> {
  await screen.findByRole('link', { name: en('nav-overview') })
  return screen.getByRole('banner')
}

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  startAt('')
})

// ── H8a.1: the component, one case per name ───────────────────────────────

test.each(NAMES)(
  'H8a.1: Icon renders %s as one svg.icon with the eight attributes, the shapes of the brief and nothing else',
  async (name) => {
    const { Icon } = await iconModule()
    const { container } = render(createElement(Icon, { name }))
    const svgs = container.querySelectorAll('svg')
    expect(svgs.length, `${name}: exactly one svg, no wrapper`).toBe(1)
    const svg = svgs[0]!
    expect(svg.getAttribute('class'), `${name}: the class CSS sizes`).toBe(
      'icon',
    )
    for (const [key, value] of Object.entries(ICON_ATTRS))
      expect(svg.getAttribute(key), `${name}: the svg's ${key}`).toBe(value)
    for (const key of BANNED)
      expect(
        svg.hasAttribute(key),
        `${name}: no ${key} attribute: the CSS sizes the box, and the icon is decorative, so it carries no name of its own`,
      ).toBe(false)
    expect(
      [...svg.children].map(childOf),
      `${name}: the children of the brief's shapes block, in order, with every attribute`,
    ).toEqual(SHAPES[name])
    expect(svg.textContent, `${name}: the svg holds no text`).toBe('')
  },
)

// ── H8a.2: the nav ────────────────────────────────────────────────────────

test('H8a.2: the Overview link holds Icon house then its text, the Server profiles link Icon server (17a.2), the Instance profiles link Icon box (26.1), the Model profiles link Icon layers, the host link Icon computer (34 NL.2), the About link Icon info, each instance link Icon box, and the names by role are unchanged (amended by 62 GE.2)', async () => {
  openApp()
  const nav = await screen.findByRole('navigation', { name: en('nav-label') })
  await within(nav).findByRole('link', { name: 'default' })
  const overview = within(nav).getByRole('link', { name: en('nav-overview') })
  expectIcon(overview, 'house', 'the Overview link')
  expect(
    text(overview),
    'the text is the string, so the name the screen reader reads is unchanged',
  ).toBe(en('nav-overview'))
  const profiles = within(nav).getByRole('link', {
    name: en('nav-model-profiles'),
  })
  expectIcon(profiles, 'layers', 'the Model profiles link')
  expect(text(profiles), 'and its name').toBe(en('nav-model-profiles'))
  // Brief 16, 17a.2 (decision 1): the Server profiles entry joins the group,
  // before it, with the `server` icon.
  const serverProfiles = within(nav).getByRole('link', {
    name: en('nav-server-profiles'),
  })
  expectIcon(serverProfiles, 'server', 'the Server profiles link (17a.2)')
  expect(text(serverProfiles), 'and its name').toBe(en('nav-server-profiles'))
  // Brief 26 (26.1): the Instance profiles entry joins the group, leading it,
  // with the `box` icon (an instance profile names an instance's shape).
  const instanceProfiles = within(nav).getByRole('link', {
    name: en('nav-instance-profiles'),
  })
  expectIcon(instanceProfiles, 'box', 'the Instance profiles link (26.1)')
  expect(text(instanceProfiles), 'and its name').toBe(
    en('nav-instance-profiles'),
  )
  expect(
    before(instanceProfiles, serverProfiles),
    '26.1: Instance profiles sits before Server profiles',
  ).toBe(true)
  expect(
    before(serverProfiles, profiles),
    '17a.2: Server profiles sits before Model profiles',
  ).toBe(true)
  // Brief 34 (NL.2): the host link is the node's name, with the computer icon.
  const node = within(nav).getByRole('link', { name: en('nav-this-node') })
  expectIcon(node, 'computer', 'the host link (34 NL.2)')
  expect(text(node), 'and its name').toBe(en('nav-this-node'))
  const about = within(nav).getByRole('link', { name: en('nav-about') })
  expectIcon(about, 'info', 'the About link (13 N.6)')
  expect(text(about), 'and its name').toBe(en('nav-about'))
  // Brief 36 (NS3.1): the Settings group's Network link, with the network icon.
  const network = within(nav).getByRole('link', {
    name: en('nav-settings-network'),
  })
  expectIcon(network, 'network', 'the Network link (36 NS3.1)')
  expect(text(network), 'and its name').toBe(en('nav-settings-network'))
  // Brief 36 (NS3b.1): System with hard-drive; the Gateway entry (78 GN.3) with waypoints.
  const system = within(nav).getByRole('link', {
    name: en('nav-settings-system'),
  })
  expectIcon(system, 'hard-drive', 'the System link (36 NS3b.1)')
  expect(text(system), 'and its name').toBe(en('nav-settings-system'))
  // 78 GN.1: the Gateway entry lands under the node after the nav's read.
  await screen.findByRole('link', { name: en('nav-node-gateway') })
  const gateway = within(nav).getByRole('link', {
    name: en('nav-node-gateway'),
  })
  expectIcon(gateway, 'waypoints', 'the Gateway link (78 GN.3)')
  expect(text(gateway), 'and its name').toBe(en('nav-node-gateway'))
  expect(
    before(node, instanceProfiles),
    'the node link leads the Nodes group, before the Profiles group (34 NL.1)',
  ).toBe(true)
  for (const id of ['default', 'coder']) {
    const link = within(nav).getByRole('link', { name: id })
    expect(text(link), `the instance link ${id} keeps its id as its text`).toBe(
      id,
    )
    // 20 N.5: the icon is what an instance link gains; its text stays the id.
    expectIcon(link, 'box', `the instance link ${id} (20 N.5)`)
  }
  expect(
    nav.querySelectorAll('svg.icon').length,
    'twelve icons in the nav: Overview, the host link (computer, 34 NL.2), the two instance links, Instance profiles, Server profiles, Model profiles, Network (36 NS3.1), System (36 NS3b.1) and the Gateway entry (waypoints, 78 GN.3), Logs (71 LG.2), About (20 N.5, N.8, N.9, 17a.2, 26.1)',
  ).toBe(12)
})

// ── H8a.3: the banner ─────────────────────────────────────────────────────

test('H8a.3 signed in: the Menu button holds Icon menu, the theme button Icon moon then its label, Sign out holds Icon log-out, and the names, ids, roles, aria-pressed, aria-expanded and tab order of H4.2 and H5a.1 are unchanged', async () => {
  openApp()
  const banner = await settledBanner()
  await screen.findByRole('button', { name: en('session-sign-out') })
  const menu = within(banner).getByRole('button', { name: en('nav-menu') })
  expectIcon(menu, 'menu', 'the Menu button')
  expect(menu.id, 'the id Escape and aria-controls use').toBe('menu-button')
  expect(
    menu.getAttribute('aria-expanded'),
    'the state the button says (H5a.7)',
  ).toBe('false')
  expect(menu.getAttribute('aria-controls'), 'and what it controls').toBe('nav')
  const theme = within(banner).getByRole('button', { name: en('theme-dark') })
  expectIcon(theme, 'moon', 'the theme button')
  expect(
    [...theme.children].map((el) => el.tagName.toLowerCase()),
    'the icon then the label, as H4.1 pins',
  ).toEqual(['svg', 'span'])
  expect(
    theme.getAttribute('aria-pressed'),
    'the state is a pressed button, not a switch (H4.1)',
  ).toBeTruthy()
  const label = theme.children[1]!
  expect(
    label.classList.contains('theme-switch-label'),
    'the label span carries the class H5 hides on narrow screens',
  ).toBe(true)
  expect(text(label), 'the label is the string, not a state word').toBe(
    en('theme-dark'),
  )
  const signOut = within(banner).getByRole('button', {
    name: en('session-sign-out'),
  })
  expectIcon(signOut, 'log-out', 'Sign out')
  expect(
    tabNames(banner),
    'the tab order in the banner is the text, in the order of H4.2: an icon adds no stop and no name',
  ).toEqual([
    en('app-name'),
    en('nav-menu'),
    en('theme-dark'),
    en('session-sign-out'),
  ])
})

test('H8a.3 signed out: the banner holds no Sign in and no Menu button (09 S1a.4), the theme icon is there as signed in, and the tab order is home then Dark theme', async () => {
  openApp({ session: 'signed-out' })
  // The session settled: the sign-in page is on screen (09 S1a.1).
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  const banner = screen.getByRole('banner')
  expect(
    within(banner).queryByRole('link', { name: en('session-sign-in') }),
    '09 S1a.4: no a.session in the banner: the page IS the form',
  ).toBeNull()
  expect(
    within(banner).queryByRole('button', { name: en('nav-menu') }),
    '09 S1a.4: no Menu button signed out',
  ).toBeNull()
  expect(
    document.getElementById('menu-button'),
    'and its id is gone with it',
  ).toBeNull()
  expectIcon(
    within(banner).getByRole('button', { name: en('theme-dark') }),
    'moon',
    'the theme button',
  )
  expect(
    tabNames(banner),
    'the tab order in the banner signed out: home, Dark theme (09 S1a.5)',
  ).toEqual([en('app-name'), en('theme-dark')])
})

// 09 S1a took the banner's Sign in link away (fe/briefs/09-signin-only.md
// section 5: `a.session` is gone), so the shape of brief 04's `log-in` row has
// no place left to draw: the map must not keep a name nothing uses.
test('09 S1a: Icon.tsx holds no log-in shape, nothing uses it since the signed-out banner lost its Sign in link (comments dropped, so a needle in a comment is no hit)', () => {
  const src = readFileSync(join(import.meta.dirname, 'Icon.tsx'), 'utf8')
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/^\s*\/\/.*$/gm, '')
  expect(
    src.includes("'log-in'"),
    'the name is gone from the map and from the union',
  ).toBe(false)
  expect(src.includes('m10 17 5-5-5-5'), 'the drawing is gone with it').toBe(
    false,
  )
  expect(
    src.includes("'log-out'"),
    'the Sign out button of a signed-in session keeps its shape',
  ).toBe(true)
})

// The shape moved into the component: the inline drawing is gone from the file,
// so a second copy of the moon cannot drift from the map.
test('H8a.3: ThemeSwitch.tsx renders Icon and holds no drawing of its own (comments dropped, so a needle in a comment is no hit)', () => {
  const src = readFileSync(join(import.meta.dirname, 'ThemeSwitch.tsx'), 'utf8')
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/^\s*\/\/.*$/gm, '')
  expect(
    src.includes('const MOON'),
    'the MOON constant is gone: the moon comes from Icon',
  ).toBe(false)
  expect(
    src.includes(SHAPES['moon']![0]![1].d),
    'the path literal of the moon is gone from the file',
  ).toBe(false)
  expect(
    src.includes('<svg'),
    'no inline svg is left in the theme switch',
  ).toBe(false)
  expect(
    src.includes('./Icon.tsx'),
    'the file takes the shape from the component',
  ).toBe(true)
})

// ── H8a.8: the sweep, and the mark of H8a.9 ───────────────────────────────

test.each([
  // Brief 20 (20 N.4, N.5): the nav gains the host label's computer and one
  // box per instance link; brief 16 (17a.2) the Server profiles entry's
  // server; brief 26 (26.1) the Instance profiles entry's box. The signed-in
  // nav draws eight: Overview, the host (computer, 34 NL.2), its two instances,
  // Instance profiles, Server profiles, Model profiles, Network (36 NS3.1),
  // About (as H8a.2).
  { signed: 'in', options: {} as BffOptions, banner: 3, nav: 12 },
  // 09 S1a.4: signed out there is no nav, so the nav has no icon to sweep and
  // the banner has the theme icon only.
  {
    signed: 'out',
    options: { session: 'signed-out' } as BffOptions,
    banner: 1,
    nav: 0,
  },
])(
  'H8a.8 signed $signed: every svg of the banner and the nav is aria-hidden and not focusable, the icons are the ones of the shell, and no icon is alone',
  async ({ options, banner: wantBanner, nav: wantNav }) => {
    openApp(options)
    // The session settles first: signed in, the nav appears with it; signed
    // out there is no nav at all (09 S1a.4), and the sign-in page is what
    // settles the read.
    if (wantNav === 0) {
      await screen.findByRole('heading', {
        level: 1,
        name: en('signin-title'),
      })
    } else {
      const nav = await screen.findByRole('navigation', {
        name: en('nav-label'),
      })
      // The instance links arrive with the list read, after the nav: their
      // icons (20 N.5) are part of the count below, so the read must land
      // first, as H8a.2 does.
      await within(nav).findByRole('link', { name: 'default' })
    }
    const banner = screen.getByRole('banner')
    const nav = screen.queryByRole('navigation', { name: en('nav-label') })
    expect(
      nav === null,
      wantNav === 0 ? 'no nav signed out (09 S1a.4)' : 'the nav is there',
    ).toBe(wantNav === 0)
    const navEl: Element = nav ?? document.createElement('div')
    const svgs = [
      ...banner.querySelectorAll('svg'),
      ...navEl.querySelectorAll('svg'),
    ]
    expect(
      svgs.length,
      'the shell draws: the banner and the nav hold svgs at all',
    ).toBeGreaterThan(0)
    for (const svg of svgs) {
      const who = `${svg.getAttribute('class') ?? 'svg of no class'} in ${
        banner.contains(svg) ? 'the banner' : 'the nav'
      }`
      expect(
        svg.getAttribute('aria-hidden'),
        `${who}: assistive technology reads the text beside it, not the drawing (H8a.8)`,
      ).toBe('true')
      expect(
        svg.getAttribute('focusable'),
        `${who}: it takes no place in the tab order (IE and legacy engines)`,
      ).toBe('false')
    }
    expect(
      banner.querySelectorAll('svg.icon').length,
      'the banner holds exactly the icons of the shell: Menu, the theme and the session part',
    ).toBe(wantBanner)
    expect(
      navEl.querySelectorAll('svg.icon').length,
      'the nav holds the icons of its named entries only',
    ).toBe(wantNav)
    expect(
      banner.querySelectorAll('svg.mark').length,
      'the mark is one svg of its own class (H8a.9: the mark does not move)',
    ).toBe(1)
    expect(
      banner.querySelectorAll('svg.mark.icon').length,
      'the mark keeps the class H3 gives it, it is not an .icon',
    ).toBe(0)
    for (const icon of [
      ...banner.querySelectorAll('.icon'),
      ...navEl.querySelectorAll('.icon'),
    ]) {
      const host = icon.parentElement
      expect(host, 'an icon has a host').not.toBeNull()
      expect(
        text(host!),
        'no icon is alone: the element that holds it holds the text it sits beside (1.4.1: nothing reads only from an icon)',
      ).not.toBe('')
    }
  },
)
