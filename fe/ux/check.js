// The UX check: the built web UI's pages at rest, in every browser that
// starts, at 1280 and 320 px, in light and dark, and on three of them with a
// theme choice stored against the OS scheme. Each state is proven rendered
// (its own marker, `expect`), then read by axe-core (the WCAG 2a, 2aa, 21aa and
// 22aa tags) and its scrollWidth compared with the viewport. At 320 px, light
// only, every state is loaded once more per text mode (200 % text, and that
// with the spacing of WCAG 1.4.12), where only the scrollWidth is read. The
// stub bff (stub.py) answers for the server: one per browser, each printing
// the port it bound, because the stub's /__set state is shared and two pages
// on one stub would race. Each selected browser runs in UX_SHARDS workers (4
// by default), each with its own stub and its own browser, and the workers run
// at the same time. The failure lines print sorted when the run ends.
// The environment narrows the run (select.js; unset selects all): UX_STATES
// (state names, comma separated, `name*` for a prefix), UX_BROWSERS
// (chromium, firefox, webkit) and UX_SHARDS (workers per browser).
// Run: npm --prefix fe run build, then npm --prefix fe/ux run check (README.md).
const { spawn } = require('child_process')
const { existsSync } = require('fs')
const path = require('path')
const zlib = require('zlib')
const { AxeBuilder } = require('@axe-core/playwright')
const pw = require('playwright')
const { coveredOnlyBySaveBar } = require('./obscured.js')
const { selectStates, selectBrowsers, selectShards, deal } = require('./select.js')

// The pages' own words, read from the strings file so a state's expect is what
// the app shows.
const S = require('../src/strings/en_US.json')
// A string of the file with its {0}, {1} filled; the key itself while the file lacks it.
const fillS = (key, ...args) => args.reduce((t, a, i) => t.replace(`{${i}}`, a), S[key] ?? key)

const DIST = path.resolve(__dirname, '..', 'dist')
const TAGS = ['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa']
const WIDTHS = [1280, 320]
const THEMES = ['light', 'dark']
const HEIGHT = 900

// The theme axis of 07-hearth-h4-theme.md 4a: nothing stored, so the page
// follows the OS scheme, and a stored choice opposite to it. A choice is only
// read where a session shows the theme button.
const CHOICES = [null, 'opposite']
const CHOICE_STATES = ['overview', 'server-profile', 'model-profile']

// The text pass of 10-reflow.md section 4: every state loaded once more per
// mode, at 320 px in the light scheme only (the modes change no colour, so
// there is nothing for axe to read and nothing for the dark scheme to show).
const TEXT_WIDTH = 320
const TEXT_THEME = 'light'
// The fold of 22 D4.35: below this width the Models table folds its Engine
// column into the name cell, which is where a probe of the folded layout reads.
const NARROW_MAX = 480
// Brief 90, slice 90b (90.12): the Model and Placement columns of the Models
// table fold into the first cell below 640 px (amends the 480 px fold of 87.5).
const FOLD_MAX = 640
// The spacing of WCAG 1.4.12 Text Spacing: line height 1.5, letter 0.12em,
// word 0.16em, paragraph 2em.
const SPACING =
  '* { line-height: 1.5 !important; letter-spacing: 0.12em !important; word-spacing: 0.16em !important } ' +
  'p { margin-bottom: 2em !important }'
const TEXT_MODES = [
  ['200%', 'html { font-size: 200% !important }'],
  ['200%+1.4.12', `html { font-size: 200% !important } ${SPACING}`],
]
// What the enlarged text needs to reach its final layout before it is read.
const TEXT_SETTLE_MS = 150

// How long the stub may take to print its port. It binds before printing, so
// this covers the interpreter start, not the requests.
const STUB_START_MS = 5000
// How long a state's marker may take to appear: the app reads the API, so a
// rendered page is a round trip away.
const RENDER_MS = 5000
// What a page needs after its marker to be at rest: the last fetch's reply
// rendered (the server document, the model profile, arrive after the heading).
const SETTLE_MS = 400

// The bounds of step 21 (PLAN, 2026-12-15): every wait of the check ends on a
// bound, so a stuck page, request or browser fails what it holds and the run
// moves on. A state takes seconds even on a loaded machine (the full run of
// 2026-12-14 averaged one state per second over three browsers), so these are
// generous: they catch a hang, never a slow state.
// How long a browser may take to launch (Playwright's own default is 180 s).
const LAUNCH_MS = 120000
// How long a browser's setup (the CSP proof and the two theme background
// reads) may take: it opens three pages, and a browser that will not open a
// page at all (the WebKit hang of 2026-12-15) fails here, once.
const SETUP_MS = 120000
// How long one state, one context or one page of a context may take.
const STATE_MS = 60000
// How long a context or browser close may take before the run moves on.
const CLOSE_MS = 20000
// How many failures in a row stop one browser: a browser that stops answering
// fails its setup or its first states on the bounds above and is left, so a
// hung engine costs minutes, not 1410 bounds.
const STRIKES = 3

// The stub's data, as stub.py gives it: the signed-in user name in the banner,
// the model profile that is there and the one that is not.
const USER = 'abcdefghijklmnopqrstuvwxyz012345'
const MODEL_PROFILE_ID = 'Qwen3-27B'
const MISSING_ID = 'No-Such-Model-Profile'
// Brief 16, 17a.11: the widest server profile of the pool list (stub.py
// `pool=long`), a 32-character id with the 8 tags of 32 characters, run by no
// instance: the row the list page has to fit at 320 px and at 200 % text.
const LONG_POOL_ID = 'abcdefghijklmnopqrstuvwxyz01234x'
// Brief 28 V2a.8: the widest row's name, 64 characters with no space.
const LONG_POOL_NAME = 'Ab'.repeat(32)
// The host's name (stub.py `VERSION`), which the nav's host label reads (20 N.4).
const HOST = 'gpu-box'
// The id of the instance the stub answers by default.
const DEFAULT_ID = 'default'
// The label stub.py `list=many` gives its 40-character row (16 17f.12): the longest
// the rule allows, 64 characters with no break point, so the nav pill and the
// tile have to break the name inside them.
const LONG_LABEL =
  'QWEN327BTHIRTYCHARACTERSTILELABEL0123456789012345678901234567890'
// Marks the body when the log box stands at its end, a moment after a change.
const LOG_AT_END = `new Promise((done) => setTimeout(done, 200)).then(() => {
  const box = document.querySelector('.logs-box')
  if (box.scrollHeight - box.scrollTop - box.clientHeight <= 1)
    document.body.dataset.logAtEnd = ''
})`
// Marks the body when the log box ends at the window's bottom (129 LW129.16).
const LOG_AT_BOTTOM = `new Promise((done) => setTimeout(done, 200)).then(() => {
  const box = document.querySelector('.logs-box').getBoundingClientRect()
  if (Math.abs(window.innerHeight - box.bottom) <= 1)
    document.body.dataset.logAtBottom = ''
})`
// The label stub.py `list=many` gives the `default` row: a plain one with
// spaces, the shape a name has when it is read.
const OWNED_LABEL = 'Coding assistant'
// The name of the stub's `default` instance (stub.py's one-instance answer,
// port 9931, no label): `instance-name-auto` with the engine and the port,
// which 16 17f.1 puts in the page's heading, the nav and the tile.
const DEFAULT_NAME = 'llama.cpp :9931'
// The 40-character id of the stub's list=many Strata row (stub.py MANY_ID, brief 102 section 7).
const MANY_ID = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ01234567890123'
// The engine's bind line stub.py `failure=line` answers with (the reason
// brief 67 A2 quotes: the engine's first error line, as data).
const FAILURE_LINE =
  "srv start: couldn't bind HTTP server socket, hostname: ::, port: 8580"
// The reason the `overview-failed` tile reads (67 SF.12): the keyed exit
// code filled with the stub's 1, with the reason's own prefix.
const FAILURE_CODE = S['instance-failure']?.replace(
  '{0}',
  S['api-instance-failed-exit-code']?.replace('{0}', '1'),
)
// The instance profile of brief 26 whose model `Qwen3-27B` is the entry
// (stub.py's `INSTANCE_PROFILES`: `default` lists it, on the server profile
// `default`), and the entry page's route: the page the placement cards moved to
// (brief 26, 26.10, the states `instance-profile-entry`,
// `model-profile-blocks` and `model-profile-placement` of this check).
// The Strata note's first words (107.19), the marker and the probe's text.
const NEW_ENGINE_NOTE = S['model-profile-strata-note']?.slice(0, 20)
const ENTRY_PROFILE = 'default'
const ENTRY_SERVER = 'default'
const ENTRY = `#/profiles/instance/${ENTRY_PROFILE}/models/${MODEL_PROFILE_ID}`
// The host's list, where the nav's instance links live (20 N.3).
const NAV_HOST = '#nav ul[aria-labelledby="nav-host"]'
// The display name pencil of 16 17f2.1, named by the key 17f2.10 adds: absent
// from the strings file it names a button of the text "undefined", so the state
// fails until the slice lands, as it asks.
const NAME_EDIT = `main button:has-text("${S['instance-name-edit']}")`
// The display name pencil of the three profile pages (brief 28 V2d.1), named
// by its own key: absent from the strings file it names a button of the text
// "undefined", so the states that open it fail until V2d lands, as they ask.
const PROFILE_NAME_EDIT = `main button:has-text("${S['profile-name-edit']}")`
// The start of the GPU card's as-of line (brief 14 GD1.7): the sentence of
// `model-profile-gpu-probed-at` up to its `{0}`, which the page fills with the
// probe's moment in the browser's own locale, so no state can name the whole
// sentence. The stub's probe answers, so the line lands. Brief 26 IP6c (R14)
// moves this back for the entry page, where the GPU card now sits.
const AS_OF = S['model-profile-gpu-probed-at'].split('{0}')[0]
// The start of the GPU card's budget line (brief 19, 19 G.5): the sentence of
// `model-profile-gpu-blocks-budget` up to its `{0}`, which the page fills with
// the places the facts read gives. Read on the entry page since brief 26
// IP6c (R14).
const BUDGET = S['model-profile-gpu-blocks-budget']?.split('{0}')[0]
// The legend of the third rule of brief 21's placement state (section 7): the
// string `model-profile-ot-rule` with the rule's position. Read on the entry
// page since brief 26 IP6c (R14).
const RULE3 = S['model-profile-ot-rule']?.replace('{0}', '3')
// The start of the delete's question (brief 22, 22 D.2): the string
// `model-profile-delete-question` up to its `{0}`, which the page fills with the
// profile's name. It names the Confirm group, whose selector alone is not the
// page's only group (every Field is a `fieldset`). Absent from the strings file
// until 22D lands, where the marker names a text of "undefined" and the state
// fails, as it asks.
const DELETE_QUESTION = S['model-profile-delete-question']?.split('{0}')[0]

// The refusal of a delete an instance answers with 409 `instance-profile-in-use`
// (brief 26, 26.3): the bff's words, with the id in place.
const IN_USE = (id) =>
  (S['api-instance-profile-in-use'] ?? '{0}').replace('{0}', id)

// Brief 26, slice IP6b (26.8): the add of the Model profiles section, named by
// the key the slice adds. Absent from the strings file it names a button of the
// text "undefined", so the state fails until the slice lands, as it asks.
const IP_ADD = `main button:has-text("${S['instance-profile-models-add']}")`

// Brief 91 (the states `instance-profile-entry-name-*`): the name field of a
// configuration's entry, found by its label, and the entry it is on (the stub's
// Shadow 9c0d1e2f, named Qwen3-27B_cp01).
const ENTRY_NAME_FIELD = `.field:has(label:text-is("${S['instance-profile-shadow-name']}")) input`
const ENTRY_NAME_HASH = '#/profiles/instance/coder/models/9c0d1e2f'

// The states to look at: the stub's /__set query, the route, the expect: the
// selectors (with the text they carry) only that state shows, the optional
// click: selectors clicked in order once the state is rendered (each one only
// when it is visible, and then awaited open), the optional open: one control
// clicked and the element its click brings awaited, the optional hover: the
// pointer entering one element and the element its cut text brings awaited, the
// optional menu: the Menu button clicked before the markers are read, for a
// state that reads the nav in the narrow layout, where the nav is `display:
// none` until it opens (at 1280 px the nav is the column, the button is not
// there, and the markers are read as they stand), and
// the optional `wait` steps of `opens`: an element awaited, as a step of the
// chain; `optional` on a state: its `open` and `opens` controls may be hidden
// at a width on purpose (30 N3.9); `barMax`: the Save bar at most that share of
// the viewport's height at 320 px (30 N3.11), the optional hold: the stub keeps its reads open (stub.py `load=`) so the
// state is the page while it waits, where no idle network exists to wait for. A page
// that is blank, still loading, showing an error or the wrong route has no axe
// violation, so each state proves itself rendered before it is read.
const STRATA_STATES = [
  // Brief 98.12 (S7wa): the Strata states. `engines=two` lists Strata beside
  // llama.cpp and the pools carry a Strata server profile `strata-edge` (named Edge)
  // and an instance profile `strata-ip` on it; `engines=gone` is Strata uninstalled
  // after those objects were made (engineAvailable false). The Engine radio is
  // drawn only with two engines.
  {
    name: 'server-profiles-new-engine',
    set: 'session=admin&engines=two',
    hash: '#/profiles/server',
    expect: [{ selector: '#page-heading' }],
    opens: [
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form fieldset:has(> legend :text-is("Engine"))' },
      { click: 'main form label:text-is("Strata") input', then: 'main form label:text-is("Strata") input:checked' },
    ],
  },
  {
    name: 'model-profiles-new-engine',
    probe: 'strata-note-geometry',
    set: 'session=admin&engines=two&modelpool=empty',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading' }],
    opens: [
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form fieldset:has(> legend :text-is("Engine"))' },
      // 107.19: the note's marker is the `then` of the click that draws it (an expect runs before the opens).
      { click: 'main form label:text-is("Strata") input', then: `main form fieldset:has(> legend :text-is("Engine")) .field-hint:has-text("${NEW_ENGINE_NOTE}")` },
      // 106.21, 106.23: the list has no Strata row, so no Start from (the default list holds one).
      { gone: 'main form fieldset:has(> legend :text-is("Start from"))' },
    ],
  },
  // Brief 106c (106.23): the same form with one Strata model profile in the list (stub
  // `stratamodels=one`): the Start from fieldset is drawn with its two radios.
  {
    name: 'model-profiles-new-engine-copy',
    set: 'session=admin&engines=two&stratamodels=one',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading' }],
    opens: [
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form fieldset:has(> legend :text-is("Engine"))' },
      { click: 'main form label:text-is("Strata") input', then: 'main form fieldset:has(> legend :text-is("Start from"))' },
      { click: 'main form fieldset:has(> legend :text-is("Start from")) label:has-text("empty profile") input', then: 'main form fieldset:has(> legend :text-is("Start from")) label:has-text("copy of another") input' },
    ],
  },
  {
    name: 'instance-profiles-new-engine',
    set: 'session=admin&engines=two',
    hash: '#/profiles/instance',
    expect: [{ selector: '#page-heading' }],
    opens: [
      {
        click: `main button:has(svg path[d="M12 5v14"])`,
        then: `main form select:has(option:text-is("${S['engine-suffix'].replace('{0}', 'Edge').replace('{1}', 'Strata')}"))`,
      },
    ],
  },
  {
    name: 'instances-new-engine',
    set: 'session=admin&engines=two',
    hash: '#/',
    expect: [{ selector: '#page-heading' }],
    opens: [
      {
        click: 'main button:has(svg path[d="M12 5v14"])',
        then: `main form select:has(option:text-is("${S['engine-suffix'].replace('{0}', 'Edge profile').replace('{1}', 'Strata')}"))`,
      },
    ],
  },
  {
    name: 'server-profiles-strata-row',
    set: 'session=admin&engines=two',
    hash: '#/profiles/server',
    expect: [{ selector: 'main tr:has(a[href="#/profiles/server/strata-edge"])', text: 'Strata' }],
  },
  {
    name: 'server-profiles-strata-unavailable',
    set: 'session=admin&engines=gone',
    hash: '#/profiles/server',
    expect: [{ selector: 'main tr:has(a[href="#/profiles/server/strata-edge"])', text: S['model-profiles-engine-not-available'].replace('{0}', 'Strata') }],
  },
  {
    name: 'instance-profiles-strata-row',
    set: 'session=admin&engines=two',
    hash: '#/profiles/instance',
    expect: [{ selector: 'main tr:has(a[href="#/profiles/instance/strata-ip"])', text: 'Strata' }],
  },
  {
    name: 'instance-profiles-strata-unavailable',
    set: 'session=admin&engines=gone',
    hash: '#/profiles/instance',
    expect: [{ selector: 'main tr:has(a[href="#/profiles/instance/strata-ip"])', text: S['model-profiles-engine-not-available'].replace('{0}', 'Strata') }],
  },
  {
    name: 'server-profile-strata-unavailable',
    set: 'session=admin&engines=gone',
    hash: '#/profiles/server/strata-edge',
    expect: [{ selector: 'main', text: S['server-profile-engine-unavailable'].replace('{0}', 'Strata') }],
  },
  {
    name: 'entry-strata-unavailable',
    set: 'session=admin&engines=gone',
    hash: '#/profiles/instance/strata-ip/models/Qwen3-27B',
    expect: [{ selector: 'main', text: S['entry-engine-unavailable'].replace('{0}', 'Strata') }],
  },
  {
    // Brief 98b.8 (S7wb): the Strata server profile page, one profile in the stub
    // (`strata-edge`, its Strata document): the engine line and the Backend row.
    name: 'server-profile-strata',
    set: 'session=admin&engines=two',
    hash: '#/profiles/server/strata-edge',
    expect: [
      { selector: 'main', text: S['server-profile-engine'].replace('{0}', S['engine-name-strata']) },
      { selector: 'main fieldset', text: S['strata-server-backend'] },
      // Brief 120 FU120.4: with one build installed the Backend is that build as text, not a one-option select.
      { selector: `main fieldset:has(legend :text-is("${S['strata-server-backend']}")) select`, absent: true, message: 'one build: no Backend select (FU120.4)' },
      { selector: `main fieldset:has(legend :text-is("${S['strata-server-backend']}"))`, text: S['strata-backend-hip'] },
    ],
  },
  {
    // Brief 120 FU120.4: two builds installed (`strbuilds=two`), so the Backend select stays:
    // the choose prompt and the two builds.
    name: 'server-profile-strata-two-builds',
    set: 'session=admin&engines=two&strbuilds=two',
    hash: '#/profiles/server/strata-edge',
    expect: [
      { selector: 'main fieldset', text: S['strata-server-backend'] },
      { selector: `main fieldset:has(legend :text-is("${S['strata-server-backend']}")) select` },
    ],
    probe: 'backend-select-options',
  },
  {
    // PLAN 13c: the file names a build that is not installed (`strbuilds=gone`), so the select keeps it.
    name: 'server-profile-strata-build-not-installed-13c',
    set: 'session=admin&engines=two&strbuilds=gone',
    hash: '#/profiles/server/strata-edge',
    expect: [
      {
        selector: `main fieldset:has(legend :text-is("${S['strata-server-backend']}")) select:has-text("${fillS('strata-backend-not-installed', S['strata-backend-cuda'])}")`,
        count: 1,
      },
      { selector: `main :text-is("${S['strata-server-backend-missing']}")`, count: 1 },
    ],
    probe: 'default-words-fit',
    textProbe: 'default-words-fit',
  },
  {
    // Brief 108a (DB108a.1, .2, .3): the llama.cpp server profile with the Default box
    // before the MoE direct I/O, hipBLASLt and AllReduce selects. The stub's default
    // profile leaves MoeCacheDirectIo unset, so its box is ticked and its select disabled.
    // The Resources and SDK cards are drawn open; the probe `default-box` finds a
    // `default` option or a ticked box over an enabled control.
    name: 'server-profile-default-box-108',
    probe: 'default-box',
    set: 'session=admin&key=shown',
    hash: '#/profiles/server/default',
    expect: [
      { selector: '#page-heading', text: 'default' },
      { selector: `fieldset:has(> legend :text-is("${S['server-moe-direct-io']}")) input[type=checkbox]:checked` },
    ],
  },
  {
    // Brief 108a (DB108a.6): the Strata server profile; `strata-edge` holds no AnswerRoom,
    // so the Answer room group's box is ticked over a disabled select.
    name: 'server-profile-strata-default-box-108',
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
    set: 'session=admin&engines=two',
    hash: '#/profiles/server/strata-edge',
    expect: [
      { selector: 'main', text: S['server-profile-engine'].replace('{0}', S['engine-name-strata']) },
      { selector: `fieldset:has(> legend :text-is("${S['strata-server-answer-room']}")) input[type=checkbox]:checked` },
    ],
  },
  {
    // Brief 98c.8 (S7wc): the Strata model profile page, one profile in the stub
    // (`strata-a`, its Strata document): the summary and the Model files card, then
    // the Speculation card opened by its toggle (the folded cards read by aria-expanded).
    name: 'model-profile-strata',
    set: 'session=admin&engines=two',
    hash: '#/profiles/model/strata-a',
    expect: [
      { selector: 'main', text: S['strata-model-files'] },
      { selector: 'main', text: S['strata-model-speculation'] },
    ],
    opens: [
      {
        click: `main button[aria-expanded="false"]:has(> span:text-is("${S['strata-model-speculation']}"))`,
        then: `main button[aria-expanded="true"]:has(> span:text-is("${S['strata-model-speculation']}"))`,
      },
    ],
  },
  {
    // Brief 98c.3 (S7wc): the Strata model profile without a pack: the Notice stands
    // above the first card (`strpack=empty` drops `pack` from the stub's document).
    name: 'model-profile-strata-empty-pack',
    set: 'session=admin&engines=two&strpack=empty',
    hash: '#/profiles/model/strata-a',
    expect: [
      { selector: 'main', text: S['strata-model-incomplete'] },
      { selector: 'main', text: S['strata-model-files'] },
    ],
  },
  {
    name: 'instance-strata-note',
    set: 'session=admin&engines=two&instengine=strata',
    hash: '#/instances/default',
    expect: [
      { selector: 'main p', text: S['instance-strata-port-note'] },
      { selector: 'main a[href="#/settings/gateway"]', text: S['instance-strata-gateway-link'] },
    ],
  },
  // Brief 99 (S8d6a): the prepare card. The Add form of the Strata instance profile `strata-ip`
  // with a llama.cpp model profile chosen (stub `scan=` ready, missing, two, failed), and the
  // llama.cpp model page with its button.
  {
    name: 'prepare-add-ready',
    probe: 'prepare-card-geometry',
    set: 'session=admin&engines=two&scan=ready',
    hash: '#/profiles/instance/strata-ip',
    expect: [{ selector: 'main' }],
    opens: [
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form select' },
      { select: 'main form select', value: 'Qwen3-27B', then: `main form :text("${S['prepare-writes-what']?.split('{0}')[0]}")` },
    ],
  },
  {
    name: 'prepare-add-missing',
    probe: 'prepare-card-geometry',
    set: 'session=admin&engines=two&scan=missing',
    hash: '#/profiles/instance/strata-ip',
    expect: [{ selector: 'main' }],
    opens: [
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form select' },
      { select: 'main form select', value: 'Qwen3-27B', then: `main form :text("${S['prepare-missing-next'].slice(0, 20)}")` },
    ],
  },
  {
    name: 'prepare-add-two',
    probe: 'prepare-card-geometry',
    set: 'session=admin&engines=two&scan=two',
    hash: '#/profiles/instance/strata-ip',
    expect: [{ selector: 'main' }],
    opens: [
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form select' },
      { select: 'main form select', value: 'Qwen3-27B', then: `main form :text("${S['prepare-build-legend'].slice(0, 20)}")` },
    ],
  },
  {
    name: 'prepare-add-failed',
    probe: 'prepare-card-geometry',
    set: 'session=admin&engines=two&scan=failed',
    hash: '#/profiles/instance/strata-ip',
    expect: [{ selector: 'main' }],
    opens: [
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form select' },
      { select: 'main form select', value: 'Qwen3-27B', then: `main form :text("${S['strata-scan-why-bound'].slice(0, 20)}")` },
    ],
  },
  {
    name: 'prepare-model-page',
    probe: 'prepare-card-geometry',
    set: 'session=admin&engines=two&scan=ready',
    hash: '#/profiles/model/Qwen3-27B',
    expect: [{ selector: 'main button', text: 'Add to Strata' }],
    opens: [{ click: `main button:has-text("Add to Strata")`, then: `main :text("${S['prepare-found']}")` }],
  },
  // Brief 99 (S8d6b): the Strata prepare row of the Download panel.
  {
    name: 'prepare-row-running',
    set: 'session=admin&engines=two&downloads=sprun',
    hash: '#/profiles/model',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: 'main section.download-panel', text: S['prepare-running'].replace('{0}', 'Qwen3-27B') },
      { selector: 'main section.download-panel', text: S['prepare-phase'].replace('{0}', 'Building the draft layer') },
      { selector: 'main progress', message: 'the bar' },
    ],
  },
  {
    name: 'prepare-row-starting',
    set: 'session=admin&engines=two&downloads=sprun0',
    hash: '#/profiles/model',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: 'main section.download-panel', text: S['prepare-starting-line'] },
      { selector: 'main progress:not([value])', message: 'indeterminate' },
    ],
  },
  {
    name: 'prepare-row-cancelled',
    set: 'session=admin&engines=two&downloads=spcancelled',
    hash: '#/profiles/model',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: 'main section.download-panel', text: S['prepare-cancelled'].replace('{0}', 'Qwen3-27B') },
      { selector: 'main section.download-panel button', text: S['prepare-discard'] },
    ],
  },
  {
    name: 'prepare-row-failed',
    set: 'session=admin&engines=two&downloads=spfailed',
    hash: '#/profiles/model',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: 'main section.download-panel', text: 'connection reset by peer' },
      { selector: 'main section.download-panel button', text: S['prepare-discard'] },
    ],
  },
  {
    name: 'prepare-row-done',
    set: 'session=admin&engines=two&downloads=spfinish',
    hash: '#/profiles/model',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: 'main section.download-panel a[href="#/profiles/model/strata-a"]', message: 'link to the profile' },
      { selector: 'main section.download-panel a[href="#/profiles/instance/strata-ip/models/a1b2c3d4"]', message: 'link to the configuration' },
    ],
  },
  // Brief 106b (106.11, 106.12, 106.19): a Strata prepare that finished while the user was away
  // (stub `downloads=spdone`: done on the first read) is drawn as the done row once per page load:
  // on the first mount, and not on the second (hash to the Instance profiles list and back).
  {
    name: 'prepare-row-done-return',
    set: 'session=admin&engines=two&downloads=spdone',
    hash: '#/profiles/model',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: 'main section.download-panel p[role="status"]', text: S['prepare-done'].replace('{0}', 'Qwen3-27B') },
      { selector: 'main section.download-panel a[href="#/profiles/model/strata-a"]', message: 'link to the profile' },
    ],
    opens: [
      { script: "location.hash = '#/profiles/instance'" },
      { gone: 'main section.download-panel' },
      { script: "location.hash = '#/profiles/model'" },
      { click: 'main h1', then: 'main table' },
      { gone: 'main section.download-panel' },
    ],
  },
  {
    name: 'prepare-row-done-return-instance',
    set: 'session=admin&engines=two&downloads=spdone',
    hash: '#/profiles/instance/strata-ip',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: 'main section.download-panel p[role="status"]', text: S['prepare-done'].replace('{0}', 'Qwen3-27B') },
      { selector: 'main section.download-panel a[href="#/profiles/model/strata-a"]', message: 'link to the profile' },
    ],
  },
  // Brief 107b (107.9 to 107.12): Dismiss on the done row. The stub's done row names the configuration
  // (shadowName, 107.13); the click takes the panel away and puts the focus on the page heading, and a
  // round trip to the Instance profiles list does not draw the row again.
  {
    name: 'prepare-row-done-dismiss',
    set: 'session=admin&engines=two&downloads=spdone',
    hash: '#/profiles/model',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: 'main section.download-panel a[href="#/profiles/instance/strata-ip/models/a1b2c3d4"]', text: 'Qwen 27B' },
      { selector: `main section.download-panel button.secondary:text-is("${S['download-dismiss'] ?? 'MISSING download-dismiss'}")` },
    ],
    opens: [
      { click: `main section.download-panel button:text-is("${S['download-dismiss'] ?? 'MISSING download-dismiss'}")`, then: 'main h1:focus' },
      { gone: 'main section.download-panel' },
      { script: "location.hash = '#/profiles/instance'" },
      { gone: 'main section.download-panel' },
      { script: "location.hash = '#/profiles/model'" },
      { click: 'main h1', then: 'main table' },
      { gone: 'main section.download-panel' },
    ],
  },
  {
    name: 'prepare-row-done-dismiss-instance',
    set: 'session=admin&engines=two&downloads=spdone',
    hash: '#/profiles/instance/strata-ip',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: `main section.download-panel button.secondary:text-is("${S['download-dismiss'] ?? 'MISSING download-dismiss'}")` },
    ],
    opens: [
      { click: `main section.download-panel button:text-is("${S['download-dismiss'] ?? 'MISSING download-dismiss'}")`, then: 'main h1:focus' },
      { gone: 'main section.download-panel' },
    ],
  },
  // Brief 106b (106.10, 106.19): a Discard says its sentence in the instance page's status; a prepare
  // started from the Add form takes it away (the paragraph stays mounted, empty).
  {
    name: 'instance-prepare-discard-clears',
    set: 'session=admin&engines=two&downloads=spcancelled&scan=ready&discard=ok',
    hash: '#/profiles/instance/strata-ip',
    expect: [{ selector: 'main section.download-panel h2', text: S['prepare-panel-title'] }],
    opens: [
      {
        click: `main section.download-panel button:text-is("${S['prepare-discard']}")`,
        then: `main p[role="status"]:text-is("${S['prepare-discarded'].replace('{0}', 'Qwen3-27B')}")`,
      },
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form select' },
      { select: 'main form select', value: 'Qwen3-27B', then: `main form button:text-is("${S['prepare-start']}")` },
      { click: `main form button:text-is("${S['prepare-start']}")`, then: 'main :text("Qwen3-27B")' },
      { gone: `main p[role="status"]:text-is("${S['prepare-discarded'].replace('{0}', 'Qwen3-27B')}")` },
    ],
  },
  {
    name: 'prepare-row-discard-unsafe',
    set: 'session=admin&engines=two&downloads=spdiscard&discard=unsafe',
    hash: '#/profiles/model',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: 'main section.download-panel button', text: S['prepare-discard'] },
    ],
    opens: [{ click: `main section.download-panel button:text-is("${S['prepare-discard']}")`, then: `main section.download-panel :text("${S['api-strata-discard-unsafe'].slice(0, 30)}")` }],
  },
  // Brief 98d (S7wd): the configuration page of a Strata entry (`stratacfg=one`
  // answers the entry `a1b2c3d4`, `Qwen-fast`, on), and the Configurations table
  // of the profile with one on and one off (the one-model rule, 98d.4).
  {
    name: 'strata-configuration-entry',
    set: 'session=admin&engines=two&stratacfg=nokv',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main p:text-is("${S['entry-strata-intro']}")`, text: S['entry-strata-intro'] },
      { selector: `main button:has(> span:text-is("${S['strata-entry-placement']}"))`, text: S['strata-entry-placement'] },
      { selector: `main button:has(> span:text-is("${S['strata-entry-memory']}"))`, text: S['strata-entry-memory'] },
      { selector: `main button:has(> span:text-is("${S['strata-entry-vision']}"))`, text: S['strata-entry-vision'] },
      { selector: `main button:has(> span:text-is("${S['strata-entry-adaptive']}"))`, text: S['strata-entry-adaptive'] },
      // 109 SG109.1: the Placement card has no GPUs text field, its cards are checkboxes.
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-gpu']}")) input[type="text"]`, absent: true },
      // 108c DB108c.1: no `kv` key (`stratacfg=nokv`): the KV cache format's Default box is checked and its select
      // disabled. The Context and memory card is open on arrival, so no click.
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-kv']}")) input[type="checkbox"]:checked`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-kv']}")) select[disabled]`, count: 1 },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  {
    name: 'strata-configuration-entry-badkv-108c',
    set: 'session=admin&engines=two&stratacfg=badkv',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-kv']}")) input[type="checkbox"]:checked`, absent: true },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-kv']}")) select:has-text("int4")`, count: 1 },
    ],
    probe: 'default-box',
  },
  // Brief 109s (SH2c): the Strata pages offer only what the shape takes (`stratashape=`: hy4, inkling2,
  // hy4keys). An expect is read before the opens, so what a click brings is a `then` or a `wait`.
  {
    name: 'strata-model-shape-hy4-sh2c',
    set: 'session=admin&engines=two&stratacfg=one&stratashape=hy4',
    hash: '#/profiles/model/strata-a',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-model-native']}"))`, count: 1 },
      { selector: `main :text-is("${fillS('strata-shape-fewer', 'hy4')}")`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-model-pack']}"))`, absent: true },
      { selector: `main button:has(> span:text-is("${S['strata-model-speculation']}"))`, absent: true },
      // SH2c.12: native and tokenizer are named, so no Notice; no tokenizer placeholder on this shape.
      { selector: `main :text-is("${fillS('strata-model-incomplete-own')}")`, absent: true },
      { selector: `main input[placeholder="${S['strata-model-tokenizer-placeholder']}"]`, absent: true },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  {
    name: 'strata-model-shape-keys-sh2c',
    set: 'session=admin&engines=two&stratacfg=one&stratashape=hy4keys',
    hash: '#/profiles/model/strata-a',
    expect: [
      // SH2c.4a: the Speculation card opens itself, so both notices are there on arrival.
      { selector: `main :text-is("${fillS('strata-shape-not-taken', 'hy4')}")`, count: 1 },
      { selector: `main :text-is("${fillS('strata-shape-not-taken-default', 'hy4')}")`, count: 1 },
      // SH2c.12: the hy4keys profile names no tokenizer.
      { selector: `main :text-is("${fillS('strata-model-incomplete-own')}")`, count: 1 },
    ],
    opens: [
      { fill: `main fieldset:has(> legend :text-is("${S['strata-model-native']}")) input[type="text"]`, value: '/var/lib/private-ai/strata/models/other.gguf', then: `main .save-bar button:has-text("${S['save-button']}")` },
      { click: `main .save-bar button:has-text("${S['save-button']}")`, then: `main .save-bar [role="alert"]:has-text("${S['save-invalid']}")` },
      { wait: `main fieldset:has(> legend :text-is("${S['strata-model-pack']}")) .field-error:has-text("${fillS('api-strata-shape-key', 'pack', 'hy4')}")` },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  // Brief 126 (NM4b): the model profile page of a `nemochonk` model.
  {
    name: 'strata-model-nemochonk-nm4',
    set: 'session=admin&engines=two&stratacfg=one&probe=node&stratashape=nemochonk',
    hash: '#/profiles/model/strata-a',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-model-pack']}"))`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-model-tokenizer']}"))`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-model-native']}"))`, absent: true },
      { selector: `main button:has(> span:text-is("${S['strata-model-speculation']}"))`, absent: true },
      { selector: `main :text-is("${fillS('strata-model-incomplete-nemochonk')}")`, absent: true },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  {
    name: 'strata-model-nemokeys-nm4',
    set: 'session=admin&engines=two&stratacfg=one&probe=node&stratashape=nemokeys',
    hash: '#/profiles/model/strata-a',
    expect: [
      { selector: `main :text-is("${fillS('strata-shape-not-taken', 'nemochonk')}")`, count: 1 },
      { selector: `main :text-is("${fillS('strata-shape-not-taken-default', 'nemochonk')}")`, count: 1 },
      { selector: `main :text-is("${fillS('strata-model-incomplete-nemochonk')}")`, count: 1 },
    ],
    opens: [
      { fill: `main fieldset:has(> legend :text-is("${S['strata-model-tokenizer']}")) input[type="text"]`, value: '/var/lib/private-ai/strata/tokenizers/nemotron', then: `main .save-bar button:has-text("${S['save-button']}")` },
      { click: `main .save-bar button:has-text("${S['save-button']}")`, then: `main .save-bar [role="alert"]:has-text("${S['save-invalid']}")` },
      { wait: `main fieldset:has(> legend :text-is("${S['strata-model-native']}")) .field-error:has-text("${fillS('api-strata-shape-key', 'native', 'nemochonk')}")` },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  // Brief 126 (NM4c): the configuration page of a `nemochonk` model.
  {
    name: 'strata-configuration-nemochonk-nm4',
    set: 'session=admin&engines=two&stratacfg=one&probe=node&stratashape=nemochonk',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-ram-gib']}")) input.number[value="0"]`, count: 1 },
      { selector: `main :text-is("${fillS('strata-entry-gpu-one-nemochonk')}")`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-kv']}"))`, absent: true },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-layer-split']}"))`, absent: true },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  {
    name: 'strata-configuration-nemokeys-nm4',
    set: 'session=admin&engines=two&stratacfg=one&probe=node&stratashape=nemokeys',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-kv']}")) :text-is("${fillS('strata-shape-not-taken-default', 'nemochonk')}")`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-ram-gib']}")) :text-is("${fillS('strata-entry-ram-gib-fills')}")`, count: 1 },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  // Brief 126: the free-RAM row held on a `nemochonk` entry, which refuses it.
  {
    name: 'strata-configuration-nemominfree-nm4',
    set: 'session=admin&engines=two&stratacfg=one&probe=node&stratashape=nemominfree',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-min-free']}")) :text-is("${fillS('strata-shape-not-taken-default', 'nemochonk')}")`, count: 1 },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  {
    name: 'strata-configuration-hy4-sh2c',
    set: 'session=admin&engines=two&stratacfg=one&stratashape=hy4',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-context']}"))`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-kv']}"))`, count: 1 },
      // SH2c.15: the line sits under the intro.
      { selector: `main :text-is("${fillS('strata-shape-fewer', 'hy4')}")`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-prefill']}"))`, absent: true },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-reserve']}"))`, absent: true },
    ],
    opens: [
      { wait: `main fieldset:has(> legend :text-is("${S['strata-entry-kv']}")) select:has-text("q8")` },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  {
    name: 'strata-configuration-inkling2-sh2c',
    set: 'session=admin&engines=two&stratacfg=one&stratashape=inkling2',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-reserve']}"))`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-prefill']}"))`, absent: true },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  {
    name: 'strata-configuration-keys-sh2c',
    set: 'session=admin&engines=two&stratacfg=one&stratashape=hy4keys',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main :text-is("${fillS('strata-shape-kv-not-taken', 'hy4', 'q4_0')}")`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-vision-label']}")) :text-is("${fillS('strata-shape-not-taken', 'hy4')}")`, absent: true },
    ],
    probe: ['default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  // Brief 109 (SG2): the GPUs as checkboxes, the layer split and the expert cache sliders. The probe
  // is `probe=node` (ROCm0 and ROCm1), the facts 48 blocks and 256 experts.
  {
    name: 'strata-gpu-split-109',
    // Brief 120 FU120.3: the track keeps its place when the Default box is clicked.
    probe: 'split-track-steady',
    set: 'session=admin&engines=two&stratacfg=one&stratasplit=two&probe=node',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-gpu']}")) input[type="checkbox"]:checked`, count: 2 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-layer-split']}")) input[type="range"]`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-layer-split']}"))`, text: 'Card 1: layers 0-25 (26)' },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-expert-cache']}")) input[type="range"][max="12288"]`, count: 1 },
    ],
  },
  {
    name: 'strata-gpu-split-auto-109',
    set: 'session=admin&engines=two&stratacfg=one&stratasplit=auto&probe=node',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-layer-split']}")) input[type="range"][disabled]`, count: 1 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-layer-split']}"))`, text: S['strata-entry-split-auto'] },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-expert-cache']}")) input[type="range"][disabled]`, count: 1 },
    ],
  },
  {
    name: 'strata-gpu-default-109',
    set: 'session=admin&engines=two&stratacfg=one&stratasplit=default&probe=node',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-gpu']}")) input[type="checkbox"]:not(:checked)`, count: 2 },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-gpu']}")) input[type="checkbox"]:checked`, absent: true },
      { selector: 'main', text: S['strata-entry-gpu-default'] },
      { selector: `main fieldset:has(> legend :text-is("${S['strata-entry-layer-split']}"))`, absent: true },
    ],
  },
  {
    name: 'strata-configuration-table',
    set: 'session=admin&engines=two&stratacfg=one',
    hash: '#/profiles/instance/strata-ip',
    expect: [{ selector: `main p:text-is("${S['instance-profile-strata-one-model']}")`, text: S['instance-profile-strata-one-model'] }],
  },
  // Brief 105 (105.3): the Placement cell of a Strata row. Two configurations of `strata-ip`:
  // Qwen-fast places its GPUs and its context, Qwen-slow has no key, so it reads Strata's choice.
  // A cell's parts are joined by a visually hidden ", " and a dot, so each part is pinned alone.
  {
    name: 'instance-strata-placement-105',
    set: 'session=admin&engines=two&stratacfg=placement',
    hash: '#/profiles/instance/strata-ip',
    expect: [
      { selector: 'main table.instance-profile-models', text: S['instance-profile-placement-ctx'].replace('{0}', '8192') },
      { selector: 'main table.instance-profile-models', text: S['instance-profile-placement-gpu'].replace('{0}', '0, 1') },
      { selector: 'main table.instance-profile-models', text: S['instance-profile-placement-default-strata'] },
    ],
  },
  // Brief 105 (105.11): the llama.cpp model page's Strata prepare row, its Discard (204): the
  // sentence is the status paragraph under the summary line, and visible at 1280 and 320 px.
  {
    name: 'model-prepare-discard-105',
    set: 'session=admin&engines=two&downloads=spdiscard&discard=ok',
    hash: '#/profiles/model/Qwen3-27B',
    expect: [{ selector: 'main section.download-panel h2', text: S['prepare-panel-title'] }],
    opens: [
      {
        click: `main section.download-panel button:text-is("${S['prepare-discard']}")`,
        then: `main p[role="status"]:text-is("${S['prepare-discarded'].replace('{0}', 'Qwen3-27B')}")`,
      },
    ],
  },
  // Brief 105 (105.12 to 105.14): the model page's delete, its confirm answered 409 by the manager's
  // shared-file refusal with six other profiles in one list (stub `sharedfile=six`). The alert names
  // them whole; at 320 px the same alert is measured by the two widths the state runs at.
  {
    name: 'model-profile-shared-alert-105',
    set: 'session=admin&linked=mixed&sharedfile=six',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      { click: '#model-profile-delete', then: '.save-bar fieldset.delete-files' },
      { click: '.save-bar #confirm-delete', then: '.save-bar [role="alert"] li:text-is("c-three, d")' },
    ],
    // Brief 112 (SA112.16): six profiles, six items, one of them with a comma in its name.
    probe: 'shared-alert-items',
  },
  // Brief 116 (CL116.1 to CL116.5): the model page of a llama.cpp profile whose architecture the
  // installed llama.cpp does not know (stub `arch=unknown`): the notice above the Assets card (MP121.20).
  {
    name: 'model-profile-arch-unknown',
    set: 'session=admin&arch=unknown',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    probe: 'arch-unknown-notice',
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: `main :text("${S['model-profile-arch-unknown']?.split('{0}')[0]}")` },
    ],
  },
  // Brief 112 (SA112.9): a build outside Strata's catalog: the short card.
  {
    name: 'prepare-add-custom',
    set: 'session=admin&engines=two&scan=custom',
    hash: '#/profiles/instance/strata-ip',
    expect: [{ selector: 'main' }],
    opens: [
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form select' },
      { select: 'main form select', value: 'Qwen3-27B', then: `main form :text("${S['prepare-outside-catalog-list']?.slice(0, 20)}")` },
    ],
    probe: 'outside-catalog-items-3',
  },
  {
    // Brief 116 (CL116.8): an older Strata serves no catalog: no list, the generic next step.
    name: 'prepare-add-custom-none',
    set: 'session=admin&engines=two&scan=customnone',
    hash: '#/profiles/instance/strata-ip',
    expect: [{ selector: 'main' }],
    opens: [
      { click: `main button:has(svg path[d="M12 5v14"])`, then: 'main form select' },
      { select: 'main form select', value: 'Qwen3-27B', then: `main form :text("${S['prepare-outside-catalog-next-none']?.slice(0, 20)}")` },
    ],
    probe: 'outside-catalog-none',
  },
]

// Brief 128 (CM3): the Model profile select of a configuration's page (`siblings=1` adds three model
// profiles with long names to the list). Section 6 of the brief.
const MODEL_SELECT = `main .field:has(label:text-is("${S['instance-profile-models-add-label']}")) select`
const MODEL_FIELD = `main .field:has(label:text-is("${S['instance-profile-models-add-label']}"))`
const MODEL_ENTRY = '#/profiles/instance/default/models/5e6f7a8b'
const STRATA_MODEL_ENTRY = '#/profiles/instance/strata-ip/models/a1b2c3d4'
const SAVE_128 = `main .save-bar button:has-text("${S['save-button']}")`
const lead128 = (key) => S[key]?.split('{0}')[0] || S[key]?.split('{0}')[1]
const pick128 = (value, then) => ({ select: MODEL_SELECT, value, then })
const ENTRY_MODEL_STATES = [
  {
    name: 'entry-model-128',
    set: 'session=admin&engines=two&siblings=1',
    hash: MODEL_ENTRY,
    expect: [
      { selector: MODEL_SELECT, count: 1 },
      // Brief 131 UL131.1: the two sentences are one hint.
      { selector: `${MODEL_FIELD} p.field-hint:text-is("${S['instance-profile-entry-model-hint']} ${S['instance-profile-entry-model-listed']?.replace('{0}', 'llama.cpp')}")`, count: 1 },
      { selector: `${MODEL_FIELD} :has-text("${S['instance-profile-entry-model-kept']?.split('{0}')[0]}")`, absent: true },
    ],
  },
  {
    name: 'entry-model-picked-128',
    set: 'session=admin&engines=two&siblings=1',
    hash: MODEL_ENTRY,
    expect: [{ selector: MODEL_SELECT, count: 1 }],
    opens: [
      pick128('b0000128', `${MODEL_FIELD} p.field-hint:has-text("${lead128('instance-profile-entry-model-kept')}")`),
      { wait: `${MODEL_FIELD} p.field-hint:has-text("${S['instance-profile-entry-model-layers']?.split('{0}')[0]}")` },
      { wait: `main p:has-text("${lead128('instance-profile-entry-name-other-model')}")` },
    ],
  },
  {
    name: 'entry-model-reading-128',
    set: 'session=admin&engines=two&siblings=1&pickread=hold',
    hash: MODEL_ENTRY,
    expect: [{ selector: MODEL_SELECT, count: 1 }],
    opens: [
      pick128('b0000128', `${MODEL_FIELD} :text("${S['instance-profile-entry-copy-reading']?.split('{0}')[0]}")`),
      { wait: `${SAVE_128}[aria-disabled="true"], ${SAVE_128}[disabled]` },
    ],
  },
  {
    name: 'entry-model-list-failed-128',
    set: 'session=admin&engines=two&siblings=1&listread=503',
    hash: MODEL_ENTRY,
    expect: [
      { selector: `${MODEL_FIELD} :text("${S['instance-profile-models-load-failed']}")`, count: 1 },
      { selector: `${MODEL_FIELD} button:has-text("${S['read-again']}")`, count: 1 },
    ],
  },
  {
    name: 'entry-model-unread-128',
    set: 'session=admin&engines=two&siblings=1&pickread=failed',
    hash: MODEL_ENTRY,
    expect: [{ selector: MODEL_SELECT, count: 1 }],
    opens: [
      pick128('b0000128', `${MODEL_FIELD} select[aria-invalid="true"]`),
      { wait: `${MODEL_FIELD} :text("${S['instance-profile-entry-model-unread']?.split('{0}')[1]}")` },
    ],
  },
  {
    name: 'entry-model-saved-128',
    set: 'session=admin&engines=two&siblings=1&same=running',
    hash: MODEL_ENTRY,
    expect: [{ selector: MODEL_SELECT, count: 1 }],
    opens: [
      pick128('b0000128', `${MODEL_FIELD} p.field-hint:has-text("${lead128('instance-profile-entry-model-kept')}")`),
      { click: SAVE_128, then: `main .save-bar button:has-text("${S['restart-offer-button']?.split('{0}')[0]}")` },
    ],
  },
  {
    name: 'entry-model-unfit-128',
    set: 'session=admin&engines=two&siblings=1&same=unfit',
    hash: MODEL_ENTRY,
    expect: [{ selector: MODEL_SELECT, count: 1 }],
    opens: [
      pick128('b0000128', `${MODEL_FIELD} p.field-hint:has-text("${lead128('instance-profile-entry-model-kept')}")`),
      { click: SAVE_128, then: `main .save-bar [role="alert"]:has-text("${S['unfit-bar-model']?.split('{0}')[1]?.slice(0, 40)}")` },
      { wait: `${MODEL_FIELD} p:has-text("${S['unfit-row']?.split('{0}')[1]?.split('{1}')[0]}")` },
      { wait: `main .save-bar:not(:has(button:has-text("${S['restart-offer-button']?.split('{0}')[0]}")))` },
    ],
  },
  {
    name: 'entry-model-refused-128',
    set: 'session=admin&engines=two&siblings=1&same=gone',
    hash: MODEL_ENTRY,
    expect: [{ selector: MODEL_SELECT, count: 1 }],
    opens: [
      pick128('b0000128', `${MODEL_FIELD} p.field-hint:has-text("${lead128('instance-profile-entry-model-kept')}")`),
      { click: SAVE_128, then: `${MODEL_FIELD} select[aria-invalid="true"]:focus` },
      { wait: `${MODEL_FIELD} .field-error:has-text("${S['api-no-model-profile-for-engine']?.replace('{0}', 'llama.cpp')}")` },
    ],
  },
  {
    name: 'strata-entry-model-dropped-128',
    set: 'session=admin&engines=two&stratacfg=one&stratasplit=two&siblings=1',
    hash: STRATA_MODEL_ENTRY,
    expect: [{ selector: MODEL_SELECT, count: 1 }],
    opens: [
      pick128('c0000128', `${MODEL_FIELD} p.notice.field-hint:has(svg.icon):has-text("${S['instance-profile-entry-model-dropped-next']?.split('{0}')[0]}")`),
      { wait: `main :text-is("${fillS('strata-shape-removed', 'nemochonk')}")` },
    ],
  },
  {
    name: 'strata-entry-model-twice-128',
    set: 'session=admin&engines=two&stratacfg=one&siblings=1&same=twice',
    hash: STRATA_MODEL_ENTRY,
    expect: [{ selector: MODEL_SELECT, count: 1 }],
    opens: [
      pick128('c0000128', `${MODEL_FIELD} p.notice.field-hint:has(svg.icon):has-text("${S['instance-profile-entry-model-dropped-next']?.split('{0}')[0]}")`),
      { click: SAVE_128, then: `${MODEL_FIELD} select[aria-invalid="true"]` },
      { wait: `${MODEL_FIELD} .field-error:has-text("${S['api-strata-expert-profile-save-twice']?.split('{0}')[0]}")` },
    ],
  },
]

// Brief 130 section 8 (the states `metric-*`): a metric's window, which has
// no shell. The stub's history answers the series each asks for.
const metric = ({ name, hash, expect, history = 'ok', opens, probe }) => ({
  name,
  ...(probe ? { probe } : {}),
  set: `session=admin&node=live&history=${history}`,
  hash,
  expect: [
    { selector: '.banner', absent: true },
    { selector: '.nav', absent: true },
    ...expect,
  ],
  ...(opens ? { opens } : {}),
})
const metricCharts = (count) => ({
  selector: '.metric-chart svg',
  count,
  message: `${count} charts`,
})
const noMetricChart = { selector: '.metric-chart', absent: true }
const metricWords = (key) => ({ selector: 'main p', text: S[key] })
const METRIC_STRIP = (key) => ({
  wait: `.logs-strip:has-text("${S[key]?.split('{0}')[0]}")`,
  timeout: 12000,
})
const METRIC_BAR = [
  { selector: '.metric-bar h1' },
  { selector: '.metric-bar input[type="radio"]', count: 5, message: 'the ranges' },
  { selector: '.metric-bar input[type="radio"]:checked', count: 1, message: '1 hour' },
  { selector: '#metric-live' },
]
const METRIC_STATES = [
  metric({ name: 'metric-cpu', hash: '#/metrics/cpu', expect: [...METRIC_BAR, metricCharts(2)], probe: 'metric-axes' }),
  // Brief 131 UL131.5: the dated times of 24 hours, the widest case.
  metric({
    name: 'metric-cpu-day',
    hash: '#/metrics/cpu',
    expect: [metricCharts(2)],
    probe: 'metric-times-inside',
    opens: [
      { click: `.metric-bar label:has-text("${S['node-history-range-24h']}")`, then: '.metric-chart svg' },
    ],
  }),
  metric({ name: 'metric-gpu', hash: '#/metrics/gpu/0000:03:00.0', expect: [...METRIC_BAR, metricCharts(2)] }),
  metric({
    name: 'metric-ram',
    hash: '#/metrics/ram',
    probe: 'metric-axes',
    expect: [
      metricCharts(1),
      { selector: `h2:has-text("${S['metric-temperature']}")`, absent: true },
    ],
  }),
  metric({
    name: 'metric-figures',
    hash: '#/metrics/cpu',
    expect: [metricCharts(2)],
    opens: [
      { click: 'main section.metric-chart:first-of-type summary', then: '.node-history-table' },
      { wait: '#metric-live:not(:checked)' },
      { wait: `main [role="status"]:text-is("${S['metric-figures-paused']}")` },
    ],
  }),
  metric({
    name: 'metric-lost',
    hash: '#/metrics/cpu',
    probe: 'strip-icon',
    expect: [metricCharts(2)],
    history: 'late',
    opens: [METRIC_STRIP('metric-lost')],
  }),
  metric({
    name: 'metric-session-ended',
    hash: '#/metrics/cpu',
    probe: 'strip-icon',
    expect: [metricCharts(2)],
    history: '401',
    opens: [METRIC_STRIP('metric-session-ended'), { wait: '#session-sign-in' }],
  }),
  metric({
    name: 'metric-empty',
    hash: '#/metrics/cpu',
    expect: [metricWords('node-history-empty'), noMetricChart],
    history: 'empty',
  }),
  metric({
    name: 'metric-failed',
    hash: '#/metrics/cpu',
    expect: [metricWords('node-history-failed'), noMetricChart],
    history: 'failed',
  }),
  metric({
    name: 'metric-unavailable',
    hash: '#/metrics/cpu',
    expect: [metricWords('node-usage-unavailable'), noMetricChart],
    history: 'down',
  }),
  metric({
    name: 'metric-unknown',
    hash: '#/metrics/none',
    expect: [metricWords('metric-unknown'), noMetricChart],
  }),
]

// Brief 136 section 6 (SH8b, the states `speeds-*`): the speed history's windows,
// which have no shell.
const SPEED_CONFIG = 'c5c87a87'
const speedsWindow = ({ name, speeds = 'hist', hash = `#/speeds/${SPEED_CONFIG}`, expect, opens, probe }) => ({
  name,
  ...(probe ? { probe } : {}),
  set: `session=admin&gwroutes=speeds&speeds=${speeds}`,
  hash,
  expect: [
    { selector: '.banner', absent: true },
    { selector: '.nav', absent: true },
    ...expect,
  ],
  ...(opens ? { opens } : {}),
})
const speedPlots = { selector: 'main section svg[preserveAspectRatio="none"]', count: 3, message: 'three charts' }
const speedWords = (key) => ({ selector: 'main p', text: S[key] })
const noSpeedPlots = { selector: 'main section svg[preserveAspectRatio="none"]', absent: true }
const SPEED_STATES = [
  speedsWindow({
    name: 'speeds-list',
    hash: '#/speeds',
    expect: [
      { selector: 'main ul[role="list"] > li', count: 3 },
      { selector: 'main li', text: S['speeds-not-offered'] },
    ],
  }),
  speedsWindow({ name: 'speeds-list-empty', speeds: 'hist-empty', hash: '#/speeds', expect: [speedWords('speeds-list-empty')] }),
  speedsWindow({ name: 'speeds-unavailable', speeds: 'hist-down', hash: '#/speeds', expect: [speedWords('speeds-unavailable')] }),
  speedsWindow({
    name: 'speeds-one',
    probe: ['speeds-plots', 'speeds-labels'],
    expect: [
      speedPlots,
      { selector: 'main h2', text: S['speeds-changes'] },
      { selector: 'main li', text: S['speeds-change-settings'] },
      { selector: 'main p', text: S['speeds-untimed']?.split('{0}')[0] },
      speedWords('speeds-scope'),
    ],
  }),
  // Brief 137 section 6 (SH10b): the averages before and after each change.
  speedsWindow({
    name: 'speeds-changes',
    speeds: 'hist-sides',
    probe: 'speeds-changes',
    expect: [
      speedPlots,
      { selector: 'main h2 ~ div.table-scroll table', count: 1, message: 'the table of changes' },
      { selector: 'main h2 ~ div.table-scroll tbody', count: 4, message: 'four changes' },
      { selector: 'main tbody td', text: S['speeds-side-few'] },
      { selector: 'main tbody td', text: S['speeds-side-none'] },
      { selector: 'main tbody td', text: S['speeds-side-unknown'] },
      { selector: 'main tbody th', text: S['speeds-after-growing'] },
    ],
  }),
  speedsWindow({
    name: 'speeds-two-instances',
    speeds: 'hist-two',
    expect: [speedPlots, { selector: 'main fieldset input[type="radio"]', count: 9, message: 'six ranges, All and two instances' }],
  }),
  speedsWindow({
    name: 'speeds-figures',
    expect: [speedPlots],
    opens: [
      { click: 'main section summary >> nth=0', then: 'main section table' },
      { wait: 'main input[role="switch"]:not(:checked)' },
    ],
  }),
  speedsWindow({ name: 'speeds-nomarks', speeds: 'hist-nomarks', probe: 'speeds-960-plots', expect: [speedPlots] }),
  speedsWindow({ name: 'speeds-range-empty', speeds: 'hist-range-empty', expect: [speedWords('speeds-range-empty'), noSpeedPlots] }),
  speedsWindow({
    name: 'speeds-ended',
    speeds: 'hist-ended',
    probe: 'strip-icon',
    expect: [speedPlots],
    opens: [
      { click: `main label:has-text("${S['node-history-range-7d']}")`, then: '#session-sign-in' },
      METRIC_STRIP('metric-session-ended'),
    ],
  }),
  speedsWindow({ name: 'speeds-unknown', hash: '#/speeds/nonsense', expect: [speedWords('speeds-unknown'), noSpeedPlots] }),
]

// Brief 130 section 8: the node page's tiles (node=live, the three cards).
const tileCount = (count) => ({ selector: '.metric', count, message: `${count} tiles` })
const figureLine = (text, count) => ({
  selector: 'p.metric-figures',
  text,
  count,
})
// Brief 138 section 8 (PL2, SH11g): the speeds on the node page, with no gateway
// installed. `list=speeds` gives the four instances their configurations name.
const nodeSpeeds = ({ name, speeds, list = 'speeds', expect, extra = {} }) => ({
  name,
  set: `session=admin&node=live&metrics=live&settings=nogateway&list=${list}&speeds=${speeds}`,
  hash: '#/node',
  expect: [{ selector: 'main h2', text: S['speeds-title'] }, ...expect],
  ...extra,
})
const speedSentence = (key) => ({ selector: 'main section > p.muted', text: S[key] })
const NODE_SPEED_STATES = [
  // One silent, one with old points, one with gaps; the probe turns every row
  // busy on the state's clock: nothing may move.
  nodeSpeeds({
    name: 'node-speeds',
    speeds: 'live',
    extra: { clock: true, probe: 'speeds', textProbe: 'window-link-icons', opens: [{ wait: 'main li.speed path.node-history-avg >> nth=0' }] },
    expect: [
      { selector: 'main li.speed', count: 4 },
      { selector: 'main .speed-tile svg.metric-plot', count: 8 },
      speedSentence('speeds-live-note'),
      { selector: 'main li.speed .muted', text: S['speeds-figure-none'] },
      { selector: 'main li.speed .muted', text: S['speeds-figure-last'] && S['speeds-figure-last'].split('{0}')[0] },
      { selector: 'main a[href="#/speeds"]', count: 1 },
      // 138 SP138.5: the live row, then Speeds, then System.
      { selector: 'main .usage-updated ~ section:has(li.speed)' },
    ],
  }),
  nodeSpeeds({
    name: 'node-speeds-none',
    speeds: 'quiet',
    list: 'one',
    expect: [speedSentence('speeds-live-none'), { selector: 'main li.speed', absent: true }],
  }),
  nodeSpeeds({
    name: 'node-speeds-failed',
    speeds: 'failed',
    expect: [speedSentence('speeds-live-failed'), { selector: 'main li.speed', absent: true }],
  }),
  nodeSpeeds({
    name: 'node-speeds-notices',
    speeds: 'notices',
    expect: [
      { selector: 'main section p.notice', count: 1 },
      { selector: 'main section p', text: S['speeds-not-yet'] && S['speeds-not-yet'].split('{0}')[1] },
      { selector: 'main li.speed', count: 3 },
    ],
  }),
  // PL3: the instance page.
  {
    name: 'instance-speeds',
    set: 'session=admin&speeds=one',
    hash: '#/instances/default',
    probe: 'speeds-arrival',
    expect: [
      { selector: 'main div.instance-header + section li.speed', count: 1 },
      { selector: 'main div.instance-header + section input[role="switch"]', count: 1 },
      { selector: 'main div.instance-header + section a[href="#/speeds"]', count: 1 },
    ],
  },
  {
    name: 'instance-speeds-stopped',
    set: 'session=admin&inst=inactive&speeds=quiet',
    hash: '#/instances/default',
    expect: [
      { selector: 'main div.instance-header + section > p.muted', text: S['speeds-live-none'] },
      { selector: 'main li.speed', absent: true },
    ],
  },
  {
    name: 'instance-speeds-unavailable',
    set: 'session=admin&speeds=down',
    hash: '#/instances/default',
    expect: [
      { selector: 'main div.instance-header + section > p.muted', text: S['speeds-unavailable'] },
      { selector: 'main div.instance-header + section input[role="switch"]', absent: true },
      { selector: 'main a[href="#/speeds"]', absent: true },
    ],
  },
]

const charts = ({ name, set = '', expect }) => ({
  name,
  set: `session=admin&node=live&metrics=live${set}`,
  hash: '#/node',
  expect: [{ selector: 'h2', text: S['node-usage-title'] }, ...expect],
})
const CHART_STATES = [
  charts({ name: 'node-charts', set: '', expect: [
    tileCount(8),
    { selector: '.metric a', count: 8 },
    { selector: 'p.metric-figures:has-text("61 °C")' },
    { selector: '.metric:has(a[href="#/metrics/ram"]) p.metric-figures:has-text("°C")', absent: true },
    { selector: '.metric-plot path.node-history-avg', message: 'the charts are drawn' },
    { selector: 'p', text: S['node-charts-note'] },
    // 138 SP138.5: the live row above Speeds.
    { selector: 'main .usage-updated ~ section h2', text: S['speeds-title'] },
  ] }),
  charts({ name: 'node-charts-idle', set: '&sensors=idle', expect: [tileCount(8), figureLine(S['node-gpu-idle'], 1)] }),
  charts({ name: 'node-charts-failed', set: '&sensors=failed', expect: [
    tileCount(8),
    { selector: `p.metric-figures:has-text("${S['node-gpu-use-read-failed']}")`, count: 3 },
    { selector: `p.metric-figures:has-text("${S['node-temp-failed']}")`, count: 8 },
  ] }),
  charts({ name: 'node-charts-none', set: '&sensors=none', expect: [tileCount(5)] }),
  charts({ name: 'node-charts-pending', set: '&sensors=pending', expect: [
    tileCount(8),
    { selector: `p.metric-figures:has-text("${S['node-sensor-pending']}")`, count: 3 },
  ] }),
  charts({ name: 'node-charts-gaps', set: '&history=empty', expect: [
    tileCount(8),
    { selector: '.metric-plot', count: 8 },
    { selector: '.metric-plot path', absent: true },
  ] }),
  charts({ name: 'node-charts-unread', set: '&history=failed', expect: [
    tileCount(8),
    { selector: '.metric-plot', count: 8 },
    { selector: 'p', text: S['node-charts-failed'] },
  ] }),
]

const STATES = [
  ...METRIC_STATES,
  ...CHART_STATES,
  ...SPEED_STATES,
  ...NODE_SPEED_STATES,
  ...STRATA_STATES,
  ...ENTRY_MODEL_STATES,
  // 09 S1a.1: signed out, the sign-in page is the whole of main at every
  // address, so these three are what a visitor meets at rest there.
  {
    name: 'sign-in-at-home',
    set: 'session=out',
    hash: '#/',
    expect: [
      { selector: '#page-heading', text: S['signin-title'] },
      { selector: 'input[type="password"]' },
    ],
  },
  {
    name: 'sign-in-protected',
    // A protected address: the form, and the notice that says why (09 S1a.7).
    set: 'session=out',
    hash: '#/instances/default',
    expect: [
      { selector: 'input[type="password"]' },
      { selector: 'p.notice', text: S['signin-required'] },
    ],
  },
  {
    name: 'sign-in',
    set: 'session=out',
    hash: '#/sign-in',
    // Only the sign-in form has a password field.
    expect: [{ selector: 'input[type="password"]' }],
  },
  {
    name: 'overview',
    textProbe: 'window-link-icons',
    // 138 SP138.1, SP138.4: the live traffic link beside a long host name.
    set: 'session=admin&vhost=long',
    hash: '#/',
    // The banner of a signed-in session, with the stub's user name.
    expect: [
      { selector: '#page-heading', text: S['overview-title'] },
      { selector: 'div.session span', text: USER },
      {
        selector: 'main .instances-head > h2 + a[href="#/traffic"]',
        text: S['gateway-show-traffic'],
      },
    ],
  },
  {
    // 138 SP138.2: the gateway is not installed: no link.
    name: 'overview-no-gateway',
    set: 'session=admin&settings=nogateway',
    hash: '#/',
    expect: [
      { selector: '.instances-head h2' },
      { selector: 'main a[href="#/traffic"]', absent: true },
    ],
  },
  {
    name: 'loading-boot',
    // Brief 17 U17a: the session read held, so the page is the skeleton of 300
    // ms of waiting (fe/DESIGN.md 5.2 Skeleton): a line and two boxes in main,
    // with the loading text in the DOM and out of sight.
    set: 'session=admin&load=session',
    hash: '#/',
    hold: true,
    expect: [
      { selector: 'main .skeleton' },
      { selector: 'main .skeleton-box' },
      { selector: '[role="status"]' },
      { selector: '.visually-hidden' },
    ],
  },
  {
    name: 'loading-overview',
    // The instances read held, the session answering: the tiles' skeleton, the
    // shape of the list to come (17a.3), aria-hidden.
    set: 'session=admin&load=slow',
    hash: '#/',
    hold: true,
    expect: [
      { selector: '.tile .skeleton', count: 3 },
      { selector: '[aria-hidden="true"] .skeleton' },
    ],
  },
  {
    name: 'overview-tiles',
    // The tiles of four instances (stub.py list=many): the 40-character id, the
    // badge, the engine line the second engine brings, and the boot row of a
    // signed-in session, the `dl.tile-facts` of H6b. Brief 17 U17b (17b.4): the
    // fourth tile's tags are the widest the rule allows, 8 tags of 32
    // characters, and each shows as a fixed chip of its Tags row, so the state
    // proves the chips rendered inside their tiles. The 320 px and 200 % text
    // reads of 17b.4 (no sideways scroll) are the check's own; the expanded pill
    // of 15 section 10 R5 is pinned on a tile in InstanceTileChips.test.tsx,
    // where the test can say which chip is cut (jsdom lays out nothing).
    set: 'session=admin&list=many',
    hash: '#/',
    expect: [
      { selector: 'li.tile', count: 4 },
      { selector: 'dl.tile-facts' },
      {
        selector: '.tile .chip',
        count: 13,
        message: 'the 13 chips of the four tiles: 3 + 2 + 0 + 8',
      },
      {
        // 16 17f.3: the tile's link reads the name, which is the label where
        // there is one, so the widest name the tile has to fit is the 64-character
        // label with no break point.
        selector: '.tile-id',
        count: 4,
        message: 'one name per tile',
      },
      {
        selector: '.tile-id',
        text: LONG_LABEL,
        message: 'the 64-character label, unbroken, inside its tile',
      },
      {
        selector: '.tile-id',
        text: OWNED_LABEL,
        message: 'the label of `default`, with its spaces',
      },
      {
        // 24 A1.1: every tile ends with the instance page's three run verbs,
        // in the row that wraps inside the tile: 4 tiles, 12 verbs of 40 px,
        // the targets this check reads at 320 px and at 200 % text.
        selector: '.tile .run-actions button',
        count: 12,
        message: 'the three verbs of every tile',
      },
    ],
  },
  {
    // Brief 20 section 6 (the N1 review, D2), as brief 16 17f.2 amends it: the
    // nav with the menu opened. At 1280 px the nav is the column and its markers
    // are read as they stand; at 320 px the nav is `display: none` until it
    // opens (index.css 627), so `menu: true` clicks the Menu button first.
    // `list=many` gives the links the 40-character id and the ids with a server
    // profile, so the check reads the open menu and the long id at 320 px in
    // both themes (axe and the scrollWidth), and again at 200 % text, where the
    // text pass runs every state. The link's text is the name alone, so the long
    // id is the whole of the widest pill.
    name: 'nav-open',
    set: 'session=admin&list=many',
    hash: '#/',
    menu: true,
    // The IP6a review R1: the nav column at the wide widths, read by `navColumn`.
    probe: 'nav-column',
    expect: [
      { selector: '#nav-nodes', text: S['nav-nodes'] },
      { selector: '#nav-host', text: HOST },
      {
        selector: `${NAV_HOST} a[href^="#/instances/"]`,
        count: 4,
        message: 'one link per instance of list=many, in the manager order',
      },
      {
        selector: `${NAV_HOST} .nav-instance`,
        count: 4,
        message: 'the name of each link, in the manager order',
      },
      {
        // 16 17f.2: the entry is the name alone, so the widest pill is the
        // 64-character label with no break point to find.
        selector: `${NAV_HOST} .nav-instance`,
        text: LONG_LABEL,
        message: 'the 64-character label, unbroken, inside its pill',
      },
      {
        selector: `${NAV_HOST} .nav-instance`,
        text: OWNED_LABEL,
        message: 'the label of `default`, with its spaces',
      },
      {
        selector: `${NAV_HOST} .nav-instance`,
        text: 'llama.cpp :8580',
        message: '`coder`, unlabelled with a port, named by engine and port',
      },
      {
        selector: `${NAV_HOST} .nav-instance`,
        text: S['instance-unnamed'],
        message: 'an instance with no name reads Unnamed instance, not its id',
      },
      // The entry holds the name and nothing else (17f.2: no server profile, no
      // id, no run only a reader says). A marker proves a thing is there, so the
      // check reads the four names above; the absence of the rest is pinned by
      // InstanceName17f.test.tsx.
    ],
  },
  {
    // Brief 37 NW.5: the current, unlabelled instance's name stays on one
    // line in its pill (bold, the widest it gets), and only the 64-character
    // label is cut with an ellipsis. Read by `navInstanceLine`, at 100 % text
    // only (the probes run in the width pass: at 200 % text every name is cut
    // by design, brief 37 section 1).
    name: 'nav-current-unlabelled',
    set: 'session=admin&list=many',
    hash: '#/instances/coder',
    menu: true,
    probe: 'nav-instance-line',
    expect: [
      {
        selector: `${NAV_HOST} a[aria-current="page"] .nav-instance`,
        text: 'llama.cpp :8580',
        message: 'the current link is coder, named by engine and port',
      },
    ],
  },
  {
    // Brief 16, slice 17a: the Server form moved to the server profile's own
    // page, so the form's state is that page (the markers are the same: the h1
    // and the first field's label). key=shown: with the API key withheld from
    // the session the bff fails the whole read, and the form never shows.
    // Brief 26 IP6f (26.16) takes the Port and Bind to fields off the page:
    // the form's first field is now the base URL.
    name: 'server-profile',
    set: 'session=admin&key=shown',
    hash: '#/profiles/server/default',
    expect: [
      { selector: '#page-heading', text: 'default' },
      { selector: '[id$="-OpencodeBaseUrl-label"]', text: S['server-base-url'] },
    ],
  },
  {
    // Brief 47 (NS.1, NS.4), brief 72 (BI72.1 to BI72.3): the Bootstrap
    // interface is a radio list of the node's interfaces under the AllReduce
    // select (stub.py `allreduce`); its legend names the group and the
    // loopback row is the checked one (the radios carry the names as their
    // `value`).
    name: 'server-profile-nccl',
    set: 'session=admin&key=shown&allreduce=nccl',
    hash: '#/profiles/server/default',
    expect: [
      { selector: '#page-heading', text: 'default' },
      {
        selector:
          'fieldset:has(> legend :text-is("Bootstrap interface")) input[value="lo"]:checked',
        message:
          'the Bootstrap interface group with the checked loopback row (BI72.1, BI72.3)',
      },
    ],
  },
  {
    // Brief 72 (BI72.4): a saved name the machine lacks shows as a checked
    // row after the listed ones, with the missing note (stub.py `ifname`;
    // the stub's 31-character interface is outside the rule, so the
    // long-name case is this 15-character one).
    name: 'server-profile-nccl-missing',
    set: 'session=admin&key=shown&allreduce=nccl&ifname=enp19s0f1np1x',
    hash: '#/profiles/server/default',
    expect: [
      { selector: '#page-heading', text: 'default' },
      {
        selector:
          'fieldset:has(> legend :text-is("Bootstrap interface")) input[value="enp19s0f1np1x"]:checked',
        message: 'the saved name the list lacks, checked (BI72.4)',
      },
      {
        selector:
          'fieldset:has(> legend :text-is("Bootstrap interface")) li:has(input[value="enp19s0f1np1x"]) p.muted',
        text: S['server-nccl-ifname-missing'],
        message: 'the missing note under the row (BI72.4)',
      },
    ],
  },
  {
    // Brief 72 (BI72.8): the interfaces read answers 503 (stub.py `ifaces`),
    // so the field shows the failed read's line and the Read again button,
    // and the saved row stays checked with no line.
    name: 'server-profile-nccl-down',
    set: 'session=admin&key=shown&allreduce=nccl&ifaces=down&ifname=eno1',
    hash: '#/profiles/server/default',
    expect: [
      { selector: '#page-heading', text: 'default' },
      {
        selector:
          'fieldset:has(> legend :text-is("Bootstrap interface")) p.muted',
        text: S['bind-read-failed'],
        message: 'the failed read\'s line in the field (BI72.8)',
      },
      {
        selector: 'main button',
        text: S['bind-read-again'],
        message: 'Read the interfaces again (BI72.8)',
      },
    ],
  },
  {
    // Brief 72 (BI72.9, NS.8): a saved name outside the rule at `nccl`
    // (stub.py `ifname`), refused by the client check with its error under
    // the field; the field, the error and the Save bar must sit whole at
    // 320 px and 200 % text, with no sideways scroll.
    name: 'server-profile-nccl-error',
    set: 'session=admin&key=shown&allreduce=nccl&ifname=^lo',
    hash: '#/profiles/server/default',
    expect: [{ selector: '#page-heading', text: 'default' }],
    opens: [
      // The Save bar mounts with the first edit (a clean form has none):
      // the CUDA graphs checkbox is the edit.
      {
        click: '[id$="-CudaDisableGraphs-control"]',
        then: 'main .save-bar',
      },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: '[id$="-NcclSocketIfname-error"]',
      },
    ],
  },
  {
    // Brief 27 R5.12: the Resources card's GPUs fieldset with "Only these GPUs"
    // checked and one saved id (ROCm0 is listed by the node's probe; the saved
    // Gone0 is not, so it is a missing row). `probe=node` answers the probe;
    // `devices=pick` saves ROCm0 and Gone0 (stub.py, the `devices` key).
    name: 'server-profile-devices',
    // Brief 120 FU120.1, .2: each Devices checkbox and radio is centred on its label's first line.
    probe: 'choice-centred',
    textProbe: 'choice-centred',
    set: 'session=admin&key=shown&probe=node&devices=pick',
    hash: '#/profiles/server/default',
    expect: [
      { selector: '#page-heading', text: 'default' },
      { selector: 'fieldset legend .field-label', text: S['server-devices'] },
      { selector: 'input[id$="-Devices-some"]:checked' },
      {
        selector: 'label',
        text: S['server-devices-row-missing'].split('{0}')[1],
        message: 'the saved id the probe lacks, as a missing row (27 R5.3)',
      },
    ],
  },
  {
    // Brief 27 R5.12: the devices read answers 503, so the list's place shows
    // server-devices-failed with its Read again (27 R5.5). `devicesfail=503`
    // (stub.py, the `devicesfail` key).
    name: 'server-profile-devices-failed',
    set: 'session=admin&key=shown&devicesfail=503',
    hash: '#/profiles/server/default',
    expect: [
      { selector: '#page-heading', text: 'default' },
      { selector: '[role="status"]', text: S['server-devices-failed'] },
      { selector: 'button', text: S['read-again'] },
    ],
  },
  {
    // Brief 16, 17a.10: the instance page as it is now, with no Server form:
    // its header, its tags field and the section naming its server profile.
    // 16 17f.1: the heading is the instance's name, which the stub's port spells
    // out of the id. Brief 26 IP6f (26.13): the section named by
    // `instance-server-title` leaves and the instance profile section of 26.13
    // stands in its place; the marker names the key 26.13 adds, so the state
    // fails until the slice lands, as it asks.
    name: 'instance-page',
    // Brief 120 FU120.2, .6, .7: the Address radios are 24 px and centred on their lines, the Show log
    // link is on the state line, Save address is under the Port checkbox.
    probe: ['choice-centred', 'show-log-on-state-line', 'save-address-column'],
    textProbe: 'choice-centred',
    set: 'session=admin',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      { selector: 'h2', text: S['instance-profile-title'] },
    ],
  },
  // Brief 127 (GW10.23, slice GW10b): the instance page's On request section.
  {
    name: 'instance-on-request',
    set: 'session=admin',
    hash: '#/instances/default',
    expect: [{ selector: 'main section#on-request h2', text: S['on-request-title'] }],
  },
  {
    name: 'instance-on-request-set',
    set: 'session=admin&turns=set',
    hash: '#/instances/default',
    expect: [{ selector: 'main section#on-request h2', text: S['on-request-title'] }, { selector: 'main [id="on-request-effects"] li', text: S['on-request-effect-stops-others'].split('{0}')[0] }],
  },
  {
    name: 'instance-on-request-offer',
    set: 'session=admin&turns=set',
    hash: '#/instances/default',
    expect: [{ selector: 'main section#on-request h2', text: S['on-request-title'] }],
    opens: [
      { click: `main section#on-request label:has-text("${S['on-request-turns-also'].split('{0}')[0]}")`, then: `main section#on-request label:has-text("${S['on-request-turns-also'].split('{0}')[0]}") input:checked` },
    ],
  },
  {
    name: 'instance-on-request-offer-three',
    set: 'session=admin&turns=unmarked',
    hash: '#/instances/default',
    probe: 'offer-beside-box',
    textProbe: 'offer-beside-box',
    expect: [{ selector: 'main section#on-request h2', text: S['on-request-title'] }],
  },
  {
    name: 'instance-on-request-about',
    set: 'session=admin&turns=set',
    hash: '#/instances/default',
    expect: [{ selector: 'main section#on-request h2', text: S['on-request-title'] }],
    opens: ['start', 'turns'].map((field) => (
      { click: `main section#on-request fieldset[aria-labelledby$="-${field}-label"] button.about`, then: `main [id$="-request-${field}-hint"] p` }
    )),
  },
  {
    name: 'instance-on-request-off',
    set: 'session=admin&turns=off',
    hash: '#/instances/default',
    expect: [
      { selector: 'main [id="on-request-turns-need-start"]', text: S['on-request-turns-need-start'] },
      { selector: 'main section#on-request label.check:has(input:checked:not([aria-disabled]))', text: 'NemoChonk Strata' },
      { selector: 'main [id="on-request-effects"] li', text: S['on-request-effect-blocks'].split('{0}')[0] },
    ],
  },
  {
    name: 'instance-on-request-boot',
    set: 'session=admin&turns=boot',
    hash: '#/instances/default',
    expect: [{ selector: 'main section#on-request h2', text: S['on-request-title'] }],
    opens: [
      { click: 'main section#on-request label:has-text("Embedder")', then: 'main section#on-request label:has-text("Embedder") input:checked' },
      { click: `main section#on-request button:text-is("${S['on-request-turns-save']}")`, then: 'main section#on-request p[role="alert"]' },
    ],
  },
  {
    name: 'instance-on-request-unread',
    set: 'session=admin&turns=unread',
    hash: '#/instances/default',
    expect: [{ selector: 'main section#on-request p', text: S['on-request-load-failed'] }],
  },
  {
    name: 'instance-on-request-long',
    set: 'session=admin&turns=set&unfitname=long',
    hash: '#/instances/default',
    expect: [{ selector: 'main section#on-request h2', text: S['on-request-title'] }],
  },
  {
    name: 'instance-on-request-blocked',
    set: 'session=admin&turns=blocked',
    hash: '#/instances/default',
    expect: [{ selector: 'main section#on-request h2', text: S['on-request-title'] }, { selector: 'main [id="on-request-effects"] li', text: S['on-request-effect-unmarked'].split('{0}')[0] }],
  },
  // Brief 127 (GW10.23, slice GW10c): the switch line on the page and the
  // tiles; `default` is the instance a switch stops, 0f902a3d its target.
  ...[
    ['instance-switching-wait', 'wait', '', '#/instances/default', S['switching-when-idle']],
    ['instance-switching-stop', 'stop', '', '#/instances/default', S['switching-stops']],
    ['instance-switching-wait-target', 'wait', '', '#/instances/0f902a3d', S['switching-waits']],
    ['instance-switching-start', 'start', '', '#/instances/0f902a3d', S['switching-starting']],
    ['instance-switching-long', 'wait', '&unfitname=long', '#/instances/default', S['switching-when-idle']],
    ['instances-turns', 'set', '', '#/', null],
    ['instances-turns-long', 'set', '&unfitname=long', '#/', null],
    ['instances-turns-wait', 'wait', '', '#/', S['switching-when-idle']],
    ['instances-turns-stop', 'stop', '', '#/', S['switching-stops']],
    ['instances-turns-start', 'start', '', '#/', S['switching-starting']],
    ['instances-turns-wait-long', 'wait', '&unfitname=long', '#/', S['switching-when-idle']],
  ].map(([name, turns, extra, hash, line]) => ({
    name,
    set: `session=admin&engines=two&turns=${turns}${extra}`,
    hash,
    expect: [
      line === null
        ? { selector: 'li.tile', text: S['on-request-turns-label'] }
        : { selector: 'main p.switching', text: line.split('{0}')[0] },
    ],
  })),
  {
    // Brief 90, slice 90a (90.1, 90.2 a, 90.3, 90.7, 90.8): the instance page's
    // Instance profile section at rest. The select labelled "Profile in use"
    // shows `default` (the profile the instance runs), the button is off, and
    // the link to the profile sits under the hint. No p above the field holds
    // only a link (the name line is gone). The probe reads both widths.
    name: 'instance-profile-switch',
    set: 'session=admin',
    hash: '#/instances/default',
    probe: 'instance-profile-switch',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      { selector: 'h2', text: S['instance-profile-title'] },
      { selector: `main label:has-text("${S['instance-profile-switch-label']}")` },
    ],
  },
  {
    // Brief 90, slice 90a (90.5, 90.8): the switch of the instance page. The
    // select is set to `coder` (the value setter of the prototype, then a
    // bubbling change), the button is pressed, the status line reads the
    // switch's words for `coder`, and the select still shows `coder` with the
    // button off. The stub records the write, so the page's next read agrees.
    name: 'instance-profile-switch-done',
    set: 'session=admin',
    hash: '#/instances/default',
    probe: 'instance-profile-switch-done',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      { selector: 'h2', text: S['instance-profile-title'] },
    ],
    opens: [
      { wait: `main label:has-text("${S['instance-profile-switch-label']}")` },
      {
        script: () => {
          const sel = document.querySelector('main section.instance-server-switch select')
          const set = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set
          set.call(sel, 'coder')
          sel.dispatchEvent(new Event('change', { bubbles: true }))
        },
      },
      {
        click: `main button:has-text("${S['instance-profile-switch']}")`,
        then: `main p[role="status"]:text-is("${S['instance-profile-switched']?.replace('{0}', 'coder')}")`,
      },
    ],
  },
  {
    // Brief 90f (90.22, 90.23, 90.29): the instance page's Instance profile
    // section with a pool of one (stub `pool=one`): the select labelled "Profile
    // in use" holds the one profile the instance runs, alone, the button is
    // aria-disabled, and the Open link sits under the hint. No p above the field
    // holds only a link. The probe reads both widths.
    name: 'instance-profile-switch-one',
    set: 'session=admin&pool=one',
    hash: '#/instances/default',
    probe: 'instance-profile-switch-one',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      { selector: 'h2', text: S['instance-profile-title'] },
      {
        selector: `main section .field:has(label:text-is("${S['instance-profile-switch-label']}")) select`,
        count: 1,
        message: 'the Profile in use select is the section\'s one field (90.22)',
      },
      {
        selector: `main section button[aria-disabled="true"]:has-text("${S['instance-profile-switch']}")`,
        count: 1,
        message: 'the switch button is off with a pool of one (90.22)',
      },
      {
        selector: `main section a:has-text("${S['instance-profile-open']}")`,
        count: 1,
        message: 'the Open this instance profile link is drawn with a pool of one (90.22)',
      },
      {
        selector: 'main section > p:has(> a)',
        absent: true,
        message: 'no p above the field holds only a link (90.22)',
      },
    ],
  },
  {
    // Brief 26, slice IP6f (26.14, the brief's item 15): the instance page's
    // address section, on the record that names its host and port (stub.py
    // `hostname`/`port`). The markers name the keys 26.14 adds: absent from the
    // strings file the h2 and the Save button name a text of "undefined", so the
    // state fails until the slice lands, as it asks. The Port is the page's one
    // numeric field; the fields and the button must sit whole at 320 px and at
    // 200 % text.
    name: 'instance-address',
    set: 'session=admin',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      { selector: `main h2:has-text("${S['instance-address-title']}")` },
      {
        selector: 'main input[inputmode="numeric"]',
        count: 1,
        message: 'the Port field, the page\'s one numeric input (26.14)',
      },
      {
        selector: `main button:has-text("${S['instance-address-save']}")`,
        message: 'the Save button, after the two fields (26.14)',
      },
    ],
  },
  {
    // Brief 30 N2.2 (the state `server-profile-saved-unfit`): an edit and Save
    // changes on the server profile, whose answer leaves one row for `default`
    // (stub.py `unfit=1`): the status is save-saved with class saved-unfit and the row is its
    // alert. The one state that measures the bar with a row under the status at
    // 320 px and 200 % text.
    name: 'server-profile-saved-unfit',
    set: 'session=admin&key=shown&unfit=1&unfitname=long',
    hash: '#/profiles/server/default',
    expect: [{ selector: '#page-heading', text: 'default' }],
    opens: [
      // The Save bar mounts with the first edit (a clean form has none).
      { fill: '[id$="-ThreadsBatch-control"]', value: '2', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: 'main .save-bar .not-converged-rows .notice',
      },
    ],
  },
  {
    // Brief 30 N3.10 (the state `server-profile-saved-unfit-many`): the same
    // save answers two rows, for `default` and the instance labelled with the
    // 64-character name of list=many, and `default` runs, so the bar offers its
    // Restart. The bar is at most half the viewport at 320 px (N3.11).
    name: 'server-profile-saved-unfit-many',
    set: 'session=admin&key=shown&unfit=2&list=many&unfitname=long',
    hash: '#/profiles/server/default',
    expect: [{ selector: '#page-heading', text: 'default' }],
    barMax: 0.5,
    opens: [
      // The Save bar mounts with the first edit (a clean form has none).
      { fill: '[id$="-ThreadsBatch-control"]', value: '2', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: 'main .save-bar .not-converged-rows .notice',
      },
      { wait: 'main .save-bar .restart-offer button' },
    ],
  },
  {
    // Brief 56 RO.11 (the review's advice 1): the save of `default` answers two
    // running instances, `default` and the one labelled with the 64-character
    // LONG_LABEL of list=many, so the Save bar offers two Restarts, one of them
    // with a name that has no break point: no sideways scroll at 320 px and at
    // 200 % text, the sentence and the buttons breaking inside the bar.
    name: 'server-profile-restart-offer-two',
    set: 'session=admin&key=shown&list=many&unfitname=long&restart2=1',
    hash: '#/profiles/server/default',
    expect: [{ selector: '#page-heading', text: 'default' }],
    opens: [
      { fill: '[id$="-ThreadsBatch-control"]', value: '2', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: 'main .save-bar .restart-offer-buttons button >> nth=1',
      },
    ],
  },
  {
    // Brief 56 RO.3, RO.11: the same offer with both Restarts clicked (the
    // stub answers each with 204): the buttons are gone and the one paragraph
    // that names both instances, the long label among them, wraps in the bar.
    name: 'server-profile-restart-offer-cleared',
    probe: 'restart-sent-links',
    sentLinks: ['#/instances/default', '#/instances/ABCDEFGHIJKLMNOPQRSTUVWXYZ01234567890123'],
    set: 'session=admin&key=shown&list=many&unfitname=long&restart2=1',
    hash: '#/profiles/server/default',
    expect: [{ selector: '#page-heading', text: 'default' }],
    opens: [
      { fill: '[id$="-ThreadsBatch-control"]', value: '2', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: 'main .save-bar .restart-offer-buttons button >> nth=1',
        timeout: 15000,
      },
      {
        click: 'main .save-bar .restart-offer-buttons button',
        then: 'main .save-bar .restart-offer p[role="status"]:not(:empty)',
      },
      {
        click: 'main .save-bar .restart-offer-buttons button',
        then: 'main .save-bar .restart-offer p[tabindex="-1"]',
      },
    ],
  },
  {
    // Brief 30 N1.3 (the state `overview-unfit`): an instance whose settings did
    // not apply has its tile's notice, after the engine line and before the
    // facts, with the triangle icon and the words.
    name: 'overview-unfit',
    set: 'session=admin&unfit=1',
    hash: '#/',
    expect: [
      { selector: 'li.tile p.notice', count: 1 },
      {
        selector: 'li.tile p.notice',
        text: S['unfit-tile'],
        message: 'the words of an unfit tile (30 N1.3)',
      },
    ],
  },
  {
    // Brief 30 N1.4 (the state `instance-unfit`): the page's notice after its
    // state line, with the reason's words and the instance's name, never its id.
    name: 'instance-unfit',
    set: 'session=admin&unfit=1',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      {
        selector: 'main p.notice',
        count: 1,
        message: 'the notice of an unfit instance (30 N1.4)',
      },
    ],
  },
  {
    // Brief 15 section 7, section 10 R3 (the tags as chips): the widest the
    // rule allows, both lists at its cap, 8 tags of 32 characters the
    // instance's own and 8 the profile brings. A chip's text has no break
    // point, so at 320 px, and at 200 % text, it has to break inside the chip.
    name: 'instance-tags-long',
    set: 'session=admin&key=shown&tags=long',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      { selector: 'li.chip', count: 8 },
      { selector: '.chips-profile li.chip', count: 8 },
    ],
    // Its section 10 R5: where the text is cut, the pointer entering the chip
    // opens the expanded pill, and the read that follows sees it open (its
    // contrast, and that it adds no sideways scroll). At 1280 px a 32-character
    // tag is whole and nothing opens: the hover is a finding only where the
    // text is cut, which is the rule.
    hover: { on: 'li.chip', then: 'li.chip .chip-full' },
  },
  {
    // The new-tag pill opened, in the chip row (brief 15 section 7): the box
    // with its Add and Cancel, opened on the widest tags. R3 measured 152 px
    // of sideways scroll at 200 % text here, from a box that would not shrink.
    name: 'instance-tags-pill',
    set: 'session=admin&key=shown&tags=long',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      { selector: '.tag-add' },
    ],
    open: { click: '.tag-add', then: '.tag-new input' },
  },
  {
    // Brief 31 A.12 (section 3): the Tags card of a model profile, open, with
    // the widest tags the rule allows (8 of 32 characters): the chips break
    // inside themselves at 320 px and 200 % text, and a hover opens the full
    // text as on the instance page.
    name: 'model-profile-tags',
    set: 'session=admin&key=shown&tags=long',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: 'li.chip', count: 8 },
    ],
    hover: { on: 'li.chip', then: 'li.chip .chip-full' },
  },
  {
    // Brief 31 A.12: the new-tag box of the model profile's Tags card, opened
    // on the widest tags, as the instance page's pill state.
    name: 'model-profile-tags-pill',
    set: 'session=admin&key=shown&tags=long',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: '.tag-add' },
    ],
    // The box scrolled to the top: axe reads the page where it stands, and the
    // sticky Save bar must cover no target then (review of 19c-Fa: the Pooling
    // About landed under it at 320 px).
    opens: [
      { click: '.tag-add', then: '.tag-new input' },
      { scroll: '.tag-new input' },
    ],
  },
  {
    // Brief 16, slice 17f2 (17f2.10): the display name form opened from the
    // pencil on the instance page, on the name the stub's port spells. The
    // marker names the key 17f2.10 adds: absent from the strings file it names
    // a button of the text "undefined", so the state fails until the slice
    // lands, as it asks. The box the click opens is named by the class the page
    // carries (brief 26 IP6f puts the address section's inputs on the page, so
    // "the page's only form input" no longer names the box).
    name: 'instance-name-edit',
    set: 'session=admin',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      { selector: NAME_EDIT, message: 'the pencil, right after the name' },
    ],
    open: { click: NAME_EDIT, then: 'main .instance-name-form input' },
  },
  {
    // Brief 16, slice 17c (17c.1a, as the 17c check of 2026-11-25 amends it):
    // the Overview's create form, opened from the `+` that ends the instances
    // list. The opener carries the plus of Icon.tsx, so its selector names the
    // icon and not a text the strings file does not carry yet (the tile's run
    // verbs are text buttons, so the vertical stroke is the `+`'s own);
    // `main form` is the form 17c.1a asks for, the page's only form.
    name: 'instances-new',
    probe: 'form-in-view',
    view: { form: 'main form', focus: 'first' },
    set: 'session=admin',
    hash: '#/',
    expect: [
      { selector: '#page-heading', text: S['overview-title'] },
      {
        selector: 'main button:has(svg path[d="M12 5v14"])',
        message: 'the opener of the create form: the button with the plus',
      },
    ],
    open: {
      click: 'main button:has(svg path[d="M12 5v14"])',
      then: 'main form select:has(option)',
    },
  },
  {
    // Brief 119 (NR119.1, NR119.5): the New instance form with the instance profile read
    // down (stub `listread=down`, 503 client-unavailable): the words and, after them in the
    // same field, a Read again. The form is still revealed (brief 117).
    name: 'instances-new-pool-down',
    set: 'session=admin&listread=down',
    hash: '#/',
    probe: ['form-in-view', 'read-again-in-field'],
    view: { form: 'main form', focus: 'first' },
    expect: [
      { selector: '#page-heading', text: S['overview-title'] },
      { selector: 'main button:has(svg path[d="M12 5v14"])', message: 'the opener of the create form: the button with the plus' },
    ],
    open: {
      click: 'main button:has(svg path[d="M12 5v14"])',
      then: `main form:has-text("${S['api-client-unavailable']}"):has(button:text-is("${S['read-again']}"))`,
    },
  },
  {
    // Brief 67 SF.12: the instance page of a failed instance whose reason is
    // the engine's bind line: `p.instance-failure` right after the state, the
    // line itself in a span.mono. The sideways scroll at 320 px (SF.11) is
    // the check's own read of this state: the line wraps, the page does not.
    name: 'instance-failed',
    set: 'session=admin&inst=failed&failure=line',
    hash: '#/instances/default',
    probe: 'instance-failure-gap',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      {
        selector: 'main p.instance-failure span.mono',
        text: FAILURE_LINE,
        message: 'the reason line, the engine line in span.mono (67 SF.2)',
      },
    ],
  },
  {
    // Brief 67 SF.11 and SF.12: the same line 300 characters long, with a
    // 120-character run with no break point. The marker proves the line is
    // there; the check's sideways-scroll read at 320 px (and at 200 % text)
    // is the assertion: the line breaks anywhere, the page does not scroll.
    name: 'instance-failed-long',
    set: 'session=admin&inst=failed&failure=long',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      {
        selector: 'main p.instance-failure span.mono',
        message: 'the 300-character reason line (67 SF.11)',
      },
    ],
  },
  {
    // Brief 67 SF.12: the Overview tile of a failed instance whose reason is
    // the keyed exit code, filled with the stub's 1.
    name: 'overview-failed',
    set: 'session=admin&inst=failed&failure=code',
    hash: '#/',
    expect: [
      { selector: '#page-heading', text: S['overview-title'] },
      {
        selector: 'li.tile p.tile-failure',
        text: FAILURE_CODE,
        message: 'the tile reason line, the keyed text (67 SF.3)',
      },
    ],
  },
  {
    // Brief 67 BLs5e: the Overview tile of a failed instance whose reason is the
    // engine's bind line: the line in the body font, with no mono element, and
    // the whole line shown (the probe reads the scroll height against the box).
    name: 'overview-failed-line',
    set: 'session=admin&inst=failed&failure=line',
    hash: '#/',
    probe: 'tile-failure-whole',
    expect: [
      { selector: '#page-heading', text: S['overview-title'] },
      {
        selector: 'li.tile p.tile-failure',
        text: FAILURE_LINE,
        message: 'the tile reason line, the engine line in the body font (BLs5e)',
      },
    ],
  },
  {
    // Brief 67 SC.9: the Overview tile of a failed instance whose reason is the
    // 300-character line: the tile cuts it after three lines, with the text
    // whole in the DOM (the probe reads the height and the scroll height).
    name: 'overview-failed-long',
    set: 'session=admin&inst=failed&failure=long',
    hash: '#/',
    probe: 'tile-failure-clamp',
    expect: [
      { selector: '#page-heading', text: S['overview-title'] },
      {
        selector: 'li.tile p.tile-failure',
        message: 'the tile reason line, the 300-character line (67 SC.7)',
      },
    ],
  },
  {
    // Brief 16, slice 17c (17c.6a and 17c.7a, as the 17c check amends them):
    // the instance page of a stopped instance whose record can be removed
    // (stub.py `inst=inactive&removable=1`), with the Confirm in place of the
    // remove open. The verb is the last button of the head's run row, and the
    // group opens on the line under it: its markers are the ids 17c.7a gives
    // the two buttons, so no state names a class of the slice.
    name: 'instance-remove',
    set: 'session=admin&inst=inactive&removable=1',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      {
        selector: 'main .run-actions button',
        count: 4,
        message: 'Start, Stop, Restart and the remove verb, last (17c.6a)',
      },
    ],
    open: {
      click: 'main .run-remove',
      then: '#confirm-cancel',
    },
  },
  {
    // Brief 92 (92.1, 92.4a, section 4): the pointer enters the Remove and its
    // tip shows (hover, the harness verb `pointer:`).
    name: 'instance-remove-tip-hover',
    set: 'session=admin&inst=active&removable=1',
    hash: '#/instances/default',
    expect: [{ selector: '#page-heading', text: DEFAULT_NAME }],
    pointer: { on: `main .run-actions button:text-is("${S['instance-remove']}")`, then: `main .hint-tip:has-text("${S['instance-remove-stop-first']}")` },
    probe: 'hint-tip-clear',
  },
  {
    // Brief 92 (92.4): the pointer enters the Remove, the tip shows, then the
    // pointer leaves the box for the page: the tip is gone.
    name: 'instance-remove-tip-leave',
    set: 'session=admin&inst=active&removable=1',
    hash: '#/instances/default',
    expect: [{ selector: '#page-heading', text: DEFAULT_NAME }],
    pointer: { on: `main .run-actions button:text-is("${S['instance-remove']}")`, then: `main .hint-tip:has-text("${S['instance-remove-stop-first']}")`, leave: true },
  },
  {
    // Brief 92 (92.1, 92.2, 92.4a, 92.8, 92.13): the instance page of a running
    // instance whose record can be removed (stub.py `inst=active&removable=1`):
    // the Remove is switched off, and its reason is no visible line of the page
    // (92.2). Focus opens the reason as the Remove's tip, at the verb's inline
    // end; the tip carries the words, and stays in the viewport at 320 px and at
    // 200 % text.
    name: 'instance-remove-tip',
    set: 'session=admin&inst=active&removable=1',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      {
        selector: 'main .run-remove[aria-disabled="true"]',
        message: 'the Remove, switched off while the instance runs (92.1)',
      },
      {
        selector: `main p:visible:has-text("${S['instance-remove-stop-first']}"):not(.visually-hidden)`,
        absent: true,
        message: 'no visible line holds the reason (92.2)',
      },
    ],
    focus: {
      on: 'main .run-remove',
      then: `main .hint-tip:has-text("${S['instance-remove-stop-first']}")`,
    },
    // 92.4a: Escape keeps the end tip at 1280 px (it covers nothing) and closes
    // the fallback tip below the row at 320 px (it covers the page's text).
    keys: {
      press: 'Escape',
      then: `main .hint-tip:has-text("${S['instance-remove-stop-first']}")`,
      closesAt: 320,
      beside: 'main .run-remove',
    },
    // 92.4a (the tip covers no text at the end) and 92.8 (the verbs share a
    // centre line).
    probe: ['hint-tip-clear', 'run-verbs-centre'],
  },
  {
    // Brief 92 (92.9): the touch path. A tap on the switched-off Remove shows its
    // reason as the tip and opens no Confirm (stub.py `inst=active&removable=1`).
    // The click moves the pointer too, so a desktop run sees the hover tip as
    // well; a touch device is not in the check's browsers.
    name: 'instance-remove-tip-tap',
    set: 'session=admin&inst=active&removable=1',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      {
        selector: '#confirm-cancel',
        absent: true,
        message: 'no Confirm opens before the tap (92.9)',
      },
    ],
    open: {
      click: 'main .run-remove',
      then: `main .hint-tip:has-text("${S['instance-remove-stop-first']}")`,
      force: true,
    },
    // 92.9: Escape closes a tip a tap opened; no Confirm is drawn meanwhile.
    keys: { press: 'Escape', then: `main .hint-tip:has-text("${S['instance-remove-stop-first']}")`, none: '#confirm-cancel' },
  },
  {
    // Brief 28 V2f.7 (V2d.9): the model profile's name is 64 characters, so the
    // form the pencil opens shows the warning of a rename below the box once a
    // valid change is typed. Brief 91 (91.8) retires that warning: the form now describes its hint only,
    // so the state waits for the hint the form still shows.
    name: 'model-profile-rename',
    set: 'session=admin&pname=long',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: LONG_POOL_NAME },
      { selector: PROFILE_NAME_EDIT, message: 'the pencil, after the name' },
    ],
    opens: [
      {
        click: PROFILE_NAME_EDIT,
        then: 'main .instance-name-form input',
      },
      {
        fill: 'main .instance-name-form input',
        value: 'Cd'.repeat(32),
        then: 'main .instance-name-form .field-hint',
      },
    ],
  },
  {
    // Brief 28 V2f.7 (V2d.9): the server profile's name is 64 characters, and
    // the name `fast` is taken, so the save is refused 409 and the box is
    // marked aria-invalid.
    name: 'server-profile-rename-taken',
    set: 'session=admin&pname=long',
    hash: '#/profiles/server/default',
    expect: [
      { selector: '#page-heading', text: LONG_POOL_NAME },
      { selector: PROFILE_NAME_EDIT, message: 'the pencil, after the name' },
    ],
    opens: [
      {
        click: PROFILE_NAME_EDIT,
        then: 'main .instance-name-form input',
      },
      {
        fill: 'main .instance-name-form input',
        value: 'fast',
      },
      {
        click: 'main .instance-name-form button.primary',
        then: 'main .instance-name-form input[aria-invalid="true"]',
      },
    ],
  },
  {
    // Brief 16, slice 17a (17a.11): the pool list at its widest row, so the
    // check reads the table box and the tags cell with a 32-character id and
    // 8 tags of 32 characters in it. Brief 28 V2f.4: the box is read at 320 px
    // by `serverListNarrow`.
    name: 'server-profiles',
    set: 'session=admin&pool=long',
    hash: '#/profiles/server',
    probe: 'server-profiles-narrow',
    expect: [
      { selector: '#page-heading', text: S['server-profiles-title'] },
      {
        selector: `a[href="#/profiles/server/${LONG_POOL_ID}"]`,
        text: LONG_POOL_NAME,
      },
    ],
  },
  {
    // Brief 28 V2f.4: the pool with its two rows as the stub has them, at 320
    // px, where the table box must not scroll (the other pool is `server-profiles`).
    name: 'server-profiles-short',
    set: 'session=admin&pool=short',
    hash: '#/profiles/server',
    probe: 'server-profiles-narrow',
    expect: [{ selector: '#page-heading', text: S['server-profiles-title'] }],
  },
  {
    // Brief 28 V2a.8: the names store has no name (the names read answers
    // 503): the list shows the words Name not read and the names-failed line
    // above its table, at 320 px and at 200 % text.
    name: 'profiles-names-failed',
    set: 'session=admin&names=failed',
    hash: '#/profiles/server',
    expect: [
      { selector: '#page-heading', text: S['server-profiles-title'] },
      { selector: '[role="status"]', text: 'Some names could not be read' },
    ],
  },
  {
    // Brief 120 FU120.8: a configuration page whose names could not be read has the h1 Configuration
    // (not Model profile), the names notice with its Read again, and the summary's unread words.
    name: 'configuration-names-failed',
    set: 'session=admin&names=failed',
    hash: '#/profiles/instance/default/models/Qwen3-27B',
    expect: [
      { selector: 'main h1', text: 'Configuration' },
      { selector: '[role="status"]', text: S['names-failed'] },
      { selector: 'main button', text: S['read-again'] },
      { selector: '#instance-profile-entry-summary', text: S['name-unread'] },
    ],
  },
  {
    // Brief 16, slice 17b (17b.11): the create form of the list page, opened
    // on the widest pool, so the check reads the fields, the buttons and the
    // long table together at 320 px and at 200 % text. The opener carries the
    // plus of Icon.tsx, so its selector names the icon, not a text the strings
    // file does not carry yet; `main form` is the form 17b.1 asks for, the
    // page's only form.
    name: 'server-profiles-new',
    probe: 'form-in-view',
    view: { form: 'main form', focus: 'first' },
    set: 'session=admin&pool=long',
    hash: '#/profiles/server',
    expect: [
      { selector: '#page-heading', text: S['server-profiles-title'] },
      {
        // The plus of Icon.tsx has two strokes, and the vertical one is the
        // plus's own, so this is the only button it finds: since 22 D4.21 the
        // rows' delete is the trash can, so no row of the widest pool carries
        // the horizontal stroke any more (22 D4 review D3, 22 D4.21).
        selector: 'main button:has(svg path[d="M12 5v14"])',
        message: 'the opener of the create form: the button with the plus',
      },
    ],
    open: {
      click: 'main button:has(svg path[d="M12 5v14"])',
      then: 'main form',
    },
  },
  {
    // Brief 26 section 12 (CP, the acceptance list's item 8): the server
    // profile create form with the copy choice checked, so the check reads the
    // Start from radios and the copy select at 320 px and at 200 % text, where
    // item 6 asks that the radios wrap with no sideways scroll. The keys are
    // CP.4's, so until they land the marker names a label of the text
    // "undefined" and the state fails, as it asks.
    name: 'server-profiles-new-copy',
    set: 'session=admin&pool=long',
    hash: '#/profiles/server',
    expect: [{ selector: '#page-heading', text: S['server-profiles-title'] }],
    opens: [
      {
        click: 'main button:has(svg path[d="M12 5v14"])',
        then: 'main form',
      },
      {
        click: `main form label:has-text("${S['server-source-copy']}")`,
        then: `main form label:has-text("${S['server-profile-copy-from']}")`,
      },
    ],
  },
  {
    // Brief 24 (24 A4.1, the acceptance list's 320 px line): the instance page
    // with a 39-character IPv6 host, so the check reads the Address line, its
    // link and the 40 px Copy address button at 320 px and at 200 % text, where
    // the line must wrap with no sideways scroll. The keys are A4's, so until
    // they land the button's marker names a text of "undefined", as asked.
    name: 'instance-address-line',
    set: 'session=admin&addr=ipv6',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading', text: DEFAULT_NAME },
      {
        selector: 'main a[href^="http://[2001:0db8"]',
        message: 'the Address line: a link to the instance, the IPv6 host in brackets',
      },
      {
        selector: `main button[aria-label="${S['instance-address-copy']}"], main button:has(.visually-hidden:text-is("${S['instance-address-copy']}"))`,
        message: 'the Copy address button beside the link',
      },
    ],
  },
  {
    // Brief 24 (24 A9.1): the Instance profiles list with no row, so the check
    // reads the empty sentence that names the next step, then the list's +.
    name: 'list-empty',
    set: 'session=admin&listread=empty',
    hash: '#/profiles/instance',
    expect: [
      { selector: '#page-heading', text: S['instance-profiles-title'] },
      {
        selector: 'main p',
        text: S['instance-profiles-empty'],
        message: 'the empty text names the next step',
      },
      {
        selector: 'main button:has(svg path[d="M12 5v14"])',
        message: 'the + of the list stays after it',
      },
    ],
  },
  {
    // Brief 24 (24 A9.2): the Model profiles list whose read answers 500, so
    // the check reads the failure and the Read again button after it.
    name: 'list-read-failed',
    set: 'session=admin&listread=failed',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main p',
        text: S['model-profiles-load-failed'],
        message: 'the failure of the read',
      },
      {
        selector: `main button:has-text("${S['read-again']}")`,
        message: 'Read again follows the failure',
      },
    ],
  },
  {
    // Brief 26, slice IP6a (26.2, the brief's item 15): the instance profile
    // list at its widest row, so the check reads the table box, the count
    // cells and the Used by cell at 320 px and at 200 % text. stub.py answers
    // GET /api/profiles/instance with three profiles, one of them used by an
    // instance (its trash can is switched off) and one with no model.
    name: 'instance-profiles',
    set: 'session=admin',
    hash: '#/profiles/instance',
    // The IP6a review R2 and R3: the folded list below 480 px and the words of
    // its cells at 320 px, read by `instanceListNarrow`.
    probe: 'instance-profiles-narrow',
    expect: [
      { selector: '#page-heading', text: S['instance-profiles-title'] },
      {
        selector: 'a[href="#/profiles/instance/coder"]',
        text: 'coder',
      },
    ],
  },
  {
    // Brief 26, slice IP6a (26.4, the brief's item 15): the create form of the
    // list page, opened in place. As `server-profiles-new`, the opener carries
    // the plus of Icon.tsx, so its selector names the icon.
    name: 'instance-profiles-new',
    probe: 'form-in-view',
    view: { form: 'main form', focus: 'first' },
    set: 'session=admin',
    hash: '#/profiles/instance',
    expect: [
      { selector: '#page-heading', text: S['instance-profiles-title'] },
      {
        selector: 'main button:has(svg path[d="M12 5v14"])',
        message: 'the opener of the create form: the button with the plus',
      },
    ],
    open: {
      click: 'main button:has(svg path[d="M12 5v14"])',
      then: 'main form',
    },
  },
  {
    // Brief 26 section 12 (CP, item 8): the instance profile create form with
    // the copy choice checked, as `server-profiles-new-copy` reads the server
    // profile one.
    name: 'instance-profiles-new-copy',
    set: 'session=admin',
    hash: '#/profiles/instance',
    expect: [{ selector: '#page-heading', text: S['instance-profiles-title'] }],
    opens: [
      {
        click: 'main button:has(svg path[d="M12 5v14"])',
        then: 'main form',
      },
      {
        click: `main form label:has-text("${S['instance-profile-source-copy']}")`,
        then: `main form label:has-text("${S['instance-profile-copy-from']}")`,
      },
    ],
  },
  {
    // Brief 82 section 8 (slice S20b-5, 82.23), minus the flag (brief 83.3): the
    // create form's carry picker, `instance-profiles-new-copy`'s chain plus the
    // source chosen: the stub's `coder` row lists three named models, so the
    // picker shows with the lead and the three checked rows, each carrying its
    // in-use mark (the stub's model rows list `default`, which is not the
    // source). The select is
    // set by a `script` step: the opens' `fill` writes text inputs, a select
    // needs its value set through the prototype's setter and a change event,
    // the way fireEvent.change does. The picker's pieces are `wait` steps of
    // the chain, not `expect` markers: the check reads a state's `expect`
    // before its `opens` run, and the picker exists only once the chain has
    // chosen the source (as `instance-profiles-new-copy` proves its form the
    // same way). The row count (three) is pinned by the slice's tests.
    name: 'instance-profiles-new-carry',
    set: 'session=admin',
    hash: '#/profiles/instance',
    expect: [{ selector: '#page-heading', text: S['instance-profiles-title'] }],
    opens: [
      {
        click: 'main button:has(svg path[d="M12 5v14"])',
        then: 'main form',
      },
      {
        click: `main form label:has-text("${S['instance-profile-source-copy']}")`,
        then: `main form label:has-text("${S['instance-profile-copy-from']}")`,
      },
      {
        script: () => {
          const sel = document.querySelector('main form select[id$="-copy"]')
          const set = Object.getOwnPropertyDescriptor(
            HTMLSelectElement.prototype,
            'value',
          ).set
          set.call(sel, 'coder')
          sel.dispatchEvent(new Event('change', { bubbles: true }))
        },
      },
      { wait: `main form p:text-is("${S['instance-profile-copy-carried']}")` },
      { wait: 'main form ul.check-list li input[type="checkbox"]' },
      {
        wait: `main form ul.check-list li span.muted:has-text("${S['instance-profile-copy-in-use']}")`,
      },
    ],
  },
  {
    // Brief 26, 26.3, as the IP6a review reads it: the refusal of a delete the
    // bff answers 409 `instance-profile-in-use`. The pool at rest has a row whose
    // trash acts (`coder`: the stub lists no instance running it), and its
    // DELETE the stub refuses (`instuse=race`), the answer of a page that raced
    // an instance taking the profile. The chain opens the confirm and presses
    // Confirm, which deletes nothing, so the row stays and the list is read
    // again. The words are the bff's `{key, args}` body: a refusal in any other
    // shape shows the generic "could not be deleted" here, not this sentence.
    name: 'instance-profiles-in-use',
    set: 'session=admin&instuse=race',
    hash: '#/profiles/instance',
    expect: [
      { selector: '#page-heading', text: S['instance-profiles-title'] },
      {
        selector: 'main tbody .ot-add:not([aria-disabled="true"])',
        message: 'the − of a row no instance runs, which can act (26.3)',
      },
    ],
    opens: [
      {
        click: 'main tbody .ot-add:not([aria-disabled="true"])',
        then: 'main tr.confirm-row [role="group"]',
      },
      {
        click: 'main #confirm-delete',
        then: `main [role="alert"]:has-text("${IN_USE('coder')}")`,
      },
    ],
  },
  {
    // Brief 26, slice IP6b (26.6 and 26.7, the brief's item 15): one instance
    // profile's page with the two sections under its head, on the stub's `coder`
    // profile: the Server profile section, whose field is on screen because
    // stub.py's pool has a server profile besides the one it runs, and the
    // Model profiles section with its three entries, one of them the widest id
    // of the pool. The check reads the page at 1280 px and at 320 px, and at
    // 200 % text: the two sections, the switch's field and the table box.
    name: 'instance-profile',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    // The IP6b review R7: the Model profiles table at 320 px, read by
    // `instanceProfileModelsNarrow` (no cell breaks inside a word, the table no
    // wider than its box).
    probe: 'instance-profile-models-narrow',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: `main h2:has-text("${S['instance-profile-server-title']}")` },
      { selector: `main h2:has-text("${S['instance-profile-models-title']}")` },
      {
        selector: 'main section select',
        count: 1,
        message: 'the Server profile section has its one field (26.6)',
      },
      {
        selector: 'main table tbody tr',
        count: 3,
        message: 'one row per model entry of the profile (26.7)',
      },
    ],
  },
  {
    // Brief 90, slice 90c (90.19 (a), 90.21): the Server profile section when the
    // profile's server is in the pool (stub `office`, server `default`): the one
    // select lists the profiles with the one in use selected, the button is off,
    // the Open link to that profile sits under the field, and no p above the
    // field holds only a link (absent: the name line is gone).
    name: 'instance-profile-server-open',
    set: 'session=admin',
    hash: '#/profiles/instance/default',
    probe: 'instance-profile-server-open',
    expect: [
      { selector: '#page-heading', text: 'default' },
      { selector: `main h2:has-text("${S['instance-profile-server-title']}")` },
      {
        selector: 'main section select',
        count: 1,
        message: 'the Server profile in use select is the section\'s one field (90.19)',
      },
      {
        selector: `main section button[aria-disabled="true"]:has-text("${S['instance-profile-server-switch']}")`,
        count: 1,
        message: 'the switch button is off until a different server profile is chosen (90.19)',
      },
      {
        selector: `main section a:has-text("${S['instance-profile-server-open']}")`,
        count: 1,
        message: 'the Open this server profile link is drawn in case (a) (90.19)',
      },
      {
        selector: 'main section > p:has(> a)',
        absent: true,
        message: 'no p above the field holds only a link: the name line is gone (90.19)',
      },
    ],
  },
  {
    // Brief 90, slice 90c (90.19 (b), 90.21): the Server profile section when the
    // profile names no server profile the pool has (stub `coder`, server `coder`,
    // not in the pool): the choose option is selected, the button is off and no
    // Open link is drawn.
    name: 'instance-profile-server-none',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    probe: 'instance-profile-server-none',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: `main h2:has-text("${S['instance-profile-server-title']}")` },
      {
        selector: 'main section select',
        count: 1,
        message: 'the Server profile in use select is the section\'s one field (90.19)',
      },
      {
        selector: `main section button[aria-disabled="true"]:has-text("${S['instance-profile-server-switch']}")`,
        count: 1,
        message: 'the switch button is off in case (b) (90.19)',
      },
      {
        selector: `main section a:has-text("${S['instance-profile-server-open']}")`,
        absent: true,
        message: 'no Open link in case (b) (90.19)',
      },
    ],
  },
  {
    // Brief 90f (90.22, 90.24, 90.29): the Server profile section with a pool of
    // one (stub `pool=one`), on the profile the `default` instance profile uses
    // (its server `default` is the pool's one row): the select holds that server
    // profile alone, the button is aria-disabled, and the Open link sits under
    // the hint. No p above the field holds only a link. The probe reads both widths.
    name: 'instance-profile-server-one',
    set: 'session=admin&pool=one',
    hash: '#/profiles/instance/default',
    probe: 'instance-profile-server-one',
    expect: [
      { selector: '#page-heading', text: 'default' },
      { selector: `main h2:has-text("${S['instance-profile-server-title']}")` },
      {
        selector: `main section .field:has(label:text-is("${S['instance-profile-server-switch-label']}")) select`,
        count: 1,
        message: 'the Server profile in use select is the section\'s one field (90.22)',
      },
      {
        selector: `main section button[aria-disabled="true"]:has-text("${S['instance-profile-server-switch']}")`,
        count: 1,
        message: 'the switch button is off with a pool of one (90.22)',
      },
      {
        selector: `main section a:has-text("${S['instance-profile-server-open']}")`,
        count: 1,
        message: 'the Open this server profile link is drawn with a pool of one (90.22)',
      },
      {
        selector: 'main section > p:has(> a)',
        absent: true,
        message: 'no p above the field holds only a link (90.22)',
      },
    ],
  },
  {
    // Brief 90, slice 90c (90.5, 90.21): the switch of the server profile. The
    // select is set to another server profile of the pool (the first option that
    // is not the one in use, by the value setter of the prototype and a bubbling
    // change), the button is pressed, and the status line reads the switch's
    // words. The stub records the server, so the page's next read agrees.
    name: 'instance-profile-server-switch-done',
    set: 'session=admin',
    hash: '#/profiles/instance/office',
    probe: 'instance-profile-server-switch-done',
    expect: [
      { selector: '#page-heading', text: 'office' },
      { selector: `main h2:has-text("${S['instance-profile-server-title']}")` },
    ],
    opens: [
      { wait: `main section label:has-text("${S['instance-profile-server-switch-label']}")` },
      {
        script: () => {
          const sel = document.querySelector('main section select')
          const other = [...sel.options].find((o) => o.value !== '' && o.value !== sel.value)
          const set = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set
          set.call(sel, other.value)
          sel.dispatchEvent(new Event('change', { bubbles: true }))
        },
      },
      {
        click: `main section button:has-text("${S['instance-profile-server-switch']}")`,
        then: `main section p[role="status"]:has-text("${S['instance-profile-server-switched']?.split('{0}')[0].trim()}")`,
      },
    ],
  },
  {
    // Brief 114 (S114.6): the select is set to `fast` (the prototype's value setter and a bubbling
    // change), nothing is pressed: the Open link leads to the shown choice.
    name: 'instance-profile-server-chosen',
    set: 'session=admin',
    hash: '#/profiles/instance/default',
    probe: 'instance-profile-server-chosen',
    expect: [
      { selector: '#page-heading', text: 'default' },
      { selector: `main h2:has-text("${S['instance-profile-server-title']}")` },
    ],
    opens: [
      { wait: `main section label:has-text("${S['instance-profile-server-switch-label']}")` },
      {
        script: () => {
          const sel = document.querySelector('main section select')
          const set = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set
          set.call(sel, 'fast')
          sel.dispatchEvent(new Event('change', { bubbles: true }))
        },
      },
      { wait: `main section a[href="#/profiles/server/fast"]` },
    ],
  },
  {
    // Brief 86 (86.12, 86b): the Placement cell of a row built from the stub's
    // values. The stub's `coder` profile lists Qwen3-27B with three keys:
    // ctx-size 4096, device CUDA0,ROCm0 and one more, so its cell reads the
    // context, the GPUs, then "1 more". The first row has no keys (the muted
    // defaults line), so the state reads the second row. The dot and the hidden
    // comma are not in the text, so each part is checked on its own.
    name: 'instance-profile-placement',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    // The row's first cell shows at both widths; the parts are read by
    // `placement-default` from the cell the width shows (86.6, 87.8).
    probe: 'placement-default',
    expect: [
      {
        selector: 'main table.instance-profile-models tbody tr:has-text("Qwen3-27B") td:first-child',
        message: 'the Qwen3-27B row with its first cell (86.6)',
      },
    ],
  },
  {
    // Brief 87, slice 87a (87.8): the Placement column at 320 px, the long
    // state: the first row's name is 64 characters and its GPU list has six
    // ids. The probe reads the column's switch at both widths and the cell's
    // lines at 320 px (`placementStacked`).
    name: 'instance-profile-placement-long',
    set: 'session=admin&placement=long',
    hash: '#/profiles/instance/coder',
    probe: ['instance-profile-models-narrow', 'placement-stacked', 'placement-long', 'configurations-actions-stacked'],
    expect: [
      {
        selector: 'main table.instance-profile-models tbody tr td:first-child',
        text: 'Qwen3.6 35B A3B',
        message: 'the first row, its model read by name (87.8)',
      },
    ],
  },
  {
    // Brief 90, slice 90b (90.16): the Models table folds at 640 px, read at
    // 639, 640 and 480 px by `instanceProfileModelsFold` (it sets the widths).
    name: 'instance-profile-models-fold',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    probe: 'instance-profile-models-fold',
    expect: [
      { selector: 'main table.instance-profile-models tbody tr', message: 'the Models table has its rows (90.16)' },
    ],
  },
  {
    // Brief 26, slice IP6b (26.8, the brief's item 15): the add form of the
    // Model profiles section, opened in place. The chain is the section's `+`,
    // then the form's primary verb with nothing chosen: the page check says
    // `field-error-choose` under the select and sends nothing, so the rows
    // stay. `office` is the profile with no entry, so the select lists the
    // whole pool and the form has room to show its words at 320 px.
    name: 'instance-profile-add',
    set: 'session=admin',
    hash: '#/profiles/instance/office',
    expect: [
      { selector: '#page-heading', text: 'office' },
      { selector: `main h2:has-text("${S['instance-profile-models-title']}")` },
      { selector: IP_ADD, message: 'the section has its add (26.8)' },
    ],
    opens: [
      { click: IP_ADD, then: 'main form select' },
      {
        click: 'main form button.primary',
        then: `main form:has-text("${S['field-error-choose']}")`,
      },
    ],
  },
  {
    // Brief 115 (CT115.6): the + of a long Configurations table opens its form in view.
    name: 'instance-profile-add-long',
    set: 'session=admin&placement=long',
    hash: '#/profiles/instance/coder',
    probe: 'form-in-view',
    view: { form: 'main form[aria-labelledby$="-add-title"]', focus: '#instance-profile-models-add' },
    expect: [
      { selector: IP_ADD, message: 'the section has its add (CT115.6)' },
    ],
    opens: [
      { click: IP_ADD, then: 'main form select' },
    ],
  },
  {
    // Brief 112 (SA112.1): the add form with no model profile to add: its one Cancel closes it.
    name: 'instance-profile-add-none',
    set: 'session=admin&modelpool=empty',
    hash: '#/profiles/instance/office',
    expect: [
      { selector: '#page-heading', text: 'office' },
      { selector: IP_ADD, message: 'the section has its add (112)' },
    ],
    opens: [
      { click: IP_ADD, then: `main form .save-actions button:text-is("${S['confirm-cancel']}")` },
    ],
    probe: 'add-form-cancel',
  },
  {
    // Brief 112 (SA112.1): the pool holds one profile the names store does not name.
    name: 'instance-profile-add-unnamed',
    set: 'session=admin&modelpool=unnamed',
    hash: '#/profiles/instance/office',
    expect: [
      { selector: '#page-heading', text: 'office' },
      { selector: IP_ADD, message: 'the section has its add (112)' },
    ],
    opens: [
      { click: IP_ADD, then: `main form .save-actions button:text-is("${S['confirm-cancel']}")` },
    ],
    probe: 'add-form-cancel',
  },
  {
    // Brief 81 (S17e, section 5): the add form's copy radio checked, so the
    // CopyField's select shows. The chain is the section's `+`, then the copy
    // radio (the second of the two), then the CopyField's select (the second
    // select, shown once the copy radio is checked). `coder` is the profile
    // with rows, so the copy radios have something to copy from and show.
    name: 'instance-profile-add-copy',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: IP_ADD, message: 'the section has its add (81)' },
    ],
    opens: [
      { click: IP_ADD, then: 'main form select' },
      {
        script: () => {
          const sel = document.querySelector('main form select')
          const set = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set
          set.call(sel, 'Qwen3-27B')
          sel.dispatchEvent(new Event('change', { bubbles: true }))
        },
      },
      {
        click: 'main form input[type="radio"] >> nth=1',
        then: 'main form select >> nth=1',
      },
    ],
  },
  {
    // Brief 88 (88.2, 88.30): the add form of coder once a model is chosen. The
    // name field is prefilled with the next free name (Qwen3-27B_cp02, since
    // Qwen3-27B and Qwen3-27B_cp01 are taken), and no option is marked "(listed)".
    name: 'shadow-add-form',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: IP_ADD, message: 'the section has its add (88.2)' },
    ],
    probe: 'instance-profile-models-narrow',
    opens: [
      { click: IP_ADD, then: 'main form select' },
      {
        script: () => {
          const sel = document.querySelector('main form select')
          const set = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set
          set.call(sel, 'Qwen3-27B')
          sel.dispatchEvent(new Event('change', { bubbles: true }))
        },
      },
      { wait: 'main form input.mono[value="Qwen3-27B_cp02"]' },
      { gone: 'main form select option:has-text("(listed)")' },
    ],
  },
  {
    // Brief 88 (88.4, 88.30): the same form with a taken name. The overtyped name
    // is refused under the field, which is marked invalid.
    name: 'shadow-add-taken',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: IP_ADD, message: 'the section has its add (88.4)' },
    ],
    probe: 'instance-profile-models-narrow',
    opens: [
      { click: IP_ADD, then: 'main form select' },
      {
        script: () => {
          const sel = document.querySelector('main form select')
          const set = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set
          set.call(sel, 'Qwen3-27B')
          sel.dispatchEvent(new Event('change', { bubbles: true }))
        },
      },
      { wait: 'main form input.mono[value="Qwen3-27B_cp02"]' },
      { fill: 'main form input.mono', value: 'qwen3-27b_CP01', then: 'main form input.mono' },
      {
        click: 'main form button.primary',
        then: `main form [role="alert"]:has-text("${S['instance-profile-shadow-name-taken'].split('{0}')[0].trim()}")`,
      },
      { wait: 'main form input.mono[aria-invalid="true"]' },
    ],
  },
  {
    // Brief 88 (88.5, 88.30): the add goes through; the status names the new
    // Shadow, and its row reads "Shadow of Qwen3-27B".
    name: 'shadow-add-done',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: IP_ADD, message: 'the section has its add (88.5)' },
    ],
    probe: 'instance-profile-models-narrow',
    opens: [
      { click: IP_ADD, then: 'main form select' },
      {
        script: () => {
          const sel = document.querySelector('main form select')
          const set = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set
          set.call(sel, 'Qwen3-27B')
          sel.dispatchEvent(new Event('change', { bubbles: true }))
        },
      },
      { wait: 'main form input.mono[value="Qwen3-27B_cp02"]' },
      {
        click: 'main form button.primary',
        then: `main [role="status"]:has-text("${S['instance-profile-model-added'].split('{0}')[1].trim()}")`,
      },
      { wait: 'main tbody tr:has-text("Qwen3-27B_cp02")' },
      { wait: `main tbody tr:has-text("${S['instance-profile-model-inline'].split('{0}')[0].trim()}")` },
    ],
  },
  {
    // Brief 88 (88.13, 88.30): the row's Add another Shadow opens its form after
    // the row, with the next free name of the original (Qwen3-27B_cp02).
    name: 'shadow-another-form',
    probe: ['instance-profile-models-narrow', 'form-in-view'],
    view: { form: 'main tr.confirm-row form', focus: 'first' },
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: '#model-Qwen3-27B-another', message: 'the row has its Add another configuration (88.12)' },
    ],
    opens: [
      {
        click: '#model-Qwen3-27B-another',
        then: `main tr.confirm-row:has-text("${S['instance-profile-shadow-another-note'].split('{1}')[1].split('.')[0].trim()}")`,
      },
      { wait: 'main tr.confirm-row input.mono[value="Qwen3-27B_cp02"]' },
    ],
  },
  {
    // Brief 117 (FV117.6): the Add another form on the long placement page, where the form
    // ends below the window at 320 px before the change.
    name: 'shadow-another-long',
    set: 'session=admin&placement=long',
    hash: '#/profiles/instance/coder',
    probe: 'form-in-view',
    view: { form: 'main tr.confirm-row form', focus: 'first' },
    expect: [
      { selector: '#model-Qwen3-27B-another', message: 'the row has its Add another configuration (FV117.6)' },
    ],
    opens: [
      { click: '#model-Qwen3-27B-another', then: 'main tr.confirm-row form' },
    ],
  },
  {
    // Brief 88 (88.14, 88.30): Add Shadow in that form writes one Shadow and
    // says it was added from the row.
    name: 'shadow-another-done',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: '#model-Qwen3-27B-another', message: 'the row has its Add another configuration (88.12)' },
    ],
    probe: 'instance-profile-models-narrow',
    opens: [
      { click: '#model-Qwen3-27B-another', then: 'main tr.confirm-row' },
      {
        click: 'main tr.confirm-row button.primary',
        then: `main [role="status"]:has-text("${S['instance-profile-model-added-copied'].split('{0}')[1].split('{1}')[0].trim()}")`,
      },
    ],
  },
  {
    // Brief 88 (88.8, 88.30): the minus of Qwen3-27B_cp01 asks in place, and its
    // Confirm removes the Shadow and says so.
    name: 'shadow-remove',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: '#model-9c0d1e2f-minus', message: 'the row of Qwen3-27B_cp01 has its minus (88.8)' },
    ],
    probe: 'instance-profile-models-narrow',
    opens: [
      { click: '#model-9c0d1e2f-minus', then: `main tr button:text-is("${S['instance-profile-models-remove']}")` },
      {
        click: `main tr button:text-is("${S['instance-profile-models-remove']}")`,
        then: `main [role="status"]:has-text("${S['instance-profile-model-removed'].split('{0}')[1].trim()}")`,
      },
    ],
  },
  {
    // Brief 88 (88.19, 88.20, 88.30): the entry of a Shadow, by its stub id. Its
    // name is the h1, the name field under the summary holds it (91.1), and the
    // split paragraph links the model profile.
    name: 'shadow-entry',
    set: 'session=admin',
    hash: '#/profiles/instance/coder/models/9c0d1e2f',
    expect: [
      { selector: '#page-heading', text: 'Qwen3-27B_cp01' },
      { selector: '#instance-profile-entry-split a', message: 'the split links the model profile (88.20)' },
    ],
    opens: [
      { wait: `.field:has(label:text-is("${S['instance-profile-shadow-name']}")) input` },
      { wait: '#instance-profile-entry-split a' },
    ],
  },
  {
    // Brief 91 (91.1, 91.2): the entry of a configuration shows its name as a
    // field under the Summary, with the hint, and no line says the name is fixed.
    name: 'instance-profile-entry-name',
    set: 'session=admin',
    hash: ENTRY_NAME_HASH,
    expect: [
      { selector: '#page-heading', text: 'Qwen3-27B_cp01' },
      { selector: `.field:has(label:text-is("${S['instance-profile-shadow-name']}")) input`, message: 'the name is a field labelled as the add form (91.1)' },
      { selector: 'main', text: S['instance-profile-entry-name-hint'], message: 'the hint under the field (91.1)' },
      { selector: 'main', text: 'name is fixed', absent: true, message: 'no fixed-name line (91.1)' },
    ],
    opens: [{ wait: '#instance-profile-entry-split a' }],
  },
  {
    // Brief 91 (91.3, 91.1): a valid new name of 40 characters, typed: the warning
    // names the loaded and the typed name, and the Save bar appears. The probe
    // reads the field and the warning at 1280 and 320 px.
    name: 'instance-profile-entry-name-edited',
    set: 'session=admin',
    hash: ENTRY_NAME_HASH,
    expect: [{ selector: '#page-heading', text: 'Qwen3-27B_cp01' }],
    probe: 'instance-profile-entry-name-field',
    opens: [
      {
        fill: ENTRY_NAME_FIELD,
        value: 'Qwen3-27B_cp02-name-of-forty-charactersx',
        then: `main p:has-text("${S['instance-profile-entry-name-warning']?.split('{0}')[0]}")`,
      },
      { wait: 'main .save-bar' },
    ],
  },
  {
    // Brief 91 (91.5, 91.6): the manager refuses the name as taken (the stub's
    // ename=taken, the bff's 409 with field name). The refusal sits under the
    // field, the field is aria-invalid, and at 320 px it is not under the Save bar.
    name: 'instance-profile-entry-name-taken',
    set: 'session=admin&ename=taken',
    hash: ENTRY_NAME_HASH,
    expect: [{ selector: '#page-heading', text: 'Qwen3-27B_cp01' }],
    probe: 'instance-profile-entry-name-field',
    opens: [
      { fill: ENTRY_NAME_FIELD, value: 'Qwen3-27B', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: 'main [aria-invalid="true"]',
      },
    ],
  },
  {
    // Brief 91 (91.6): a saved rename (ename=ok) says Saved and the h1 holds the
    // new name.
    name: 'instance-profile-entry-name-saved',
    // Brief 110 (RR110.1): nothing runs `coder`, so the save is plain: no group.
    set: 'session=admin&ename=ok',
    hash: ENTRY_NAME_HASH,
    expect: [
      { selector: '#page-heading', text: 'Qwen3-27B_cp01' },
      { selector: 'main .confirm-group', absent: true, message: 'no question when nothing runs the profile (RR110.1)' },
    ],
    opens: [
      { fill: ENTRY_NAME_FIELD, value: 'Qwen3-27B_cp02', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: `main [role="status"]:has-text("${S['save-saved']}")`,
      },
      { wait: 'h1:has-text("Qwen3-27B_cp02")' },
    ],
  },
  {
    // Brief 110 (RR110.2, RR110.10): the default instance runs the profile of the
    // entry (iprofile=coder), a 40-character name asks in the Save bar; the probe
    // reads the group and its buttons inside the viewport, no sideways scroll.
    name: 'instance-profile-entry-rename-ask',
    set: 'session=admin&iprofile=coder',
    hash: ENTRY_NAME_HASH,
    expect: [{ selector: '#page-heading', text: 'Qwen3-27B_cp01' }],
    probe: 'instance-profile-entry-rename-ask',
    opens: [
      { fill: ENTRY_NAME_FIELD, value: 'Qwen3-27B_cp02-name-of-forty-charactersx', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: 'main .confirm-group #instance-profile-entry-rename-question',
      },
      { wait: '#instance-profile-entry-rename-confirm' },
    ],
  },
  {
    // Brief 110 (RR110.5): OK saves, then the restart goes: the offer's sent
    // paragraph shows and no Restart button is left. The check reads after the
    // chain: it waits for the sent words first.
    name: 'instance-profile-entry-rename-restarted',
    probe: 'restart-sent-links',
    sentLinks: ['#/instances/default'],
    set: 'session=admin&iprofile=coder&ename=running',
    hash: ENTRY_NAME_HASH,
    expect: [
      { selector: 'main .restart-offer-buttons button', absent: true, message: 'no Restart button once the restart went (RR110.5)' },
    ],
    opens: [
      { fill: ENTRY_NAME_FIELD, value: 'Qwen3-27B_cp02', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: '#instance-profile-entry-rename-confirm',
      },
      {
        click: '#instance-profile-entry-rename-confirm',
        then: `main .restart-offer p:has-text("${S['restart-offer-sent']?.split('{0}')[1]?.trim()}")`,
      },
    ],
  },
  {
    // Brief 110 (RR110.5, a Strata configuration): the same, the Strata instance
    // 0f902a3d active (strataactive=1) on the profile strata-ip.
    name: 'instance-profile-entry-rename-restarted-strata',
    probe: 'restart-sent-links',
    sentLinks: ['#/instances/0f902a3d'],
    set: 'session=admin&engines=two&stratacfg=one&list=strata&strataactive=1&iprofile=strata-ip&ename=running',
    hash: '#/profiles/instance/strata-ip/models/a1b2c3d4',
    expect: [
      { selector: 'main .restart-offer-buttons button', absent: true, message: 'no Restart button once the restart went (RR110.5)' },
    ],
    opens: [
      { fill: ENTRY_NAME_FIELD, value: 'Qwen-fast-2', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: '#instance-profile-entry-rename-confirm',
      },
      {
        click: '#instance-profile-entry-rename-confirm',
        then: `main .restart-offer p:has-text("${S['restart-offer-sent']?.split('{0}')[1]?.trim()}")`,
      },
    ],
  },
  {
    // Brief 110 (RR110.6): the restart is answered 502 (rfail=1): the offer's
    // alert, the Restart button and the bar's not-restarted line show. The chain
    // waits for each of them before the check reads.
    name: 'instance-profile-entry-rename-restart-failed',
    set: 'session=admin&iprofile=coder&ename=running&rfail=1',
    hash: ENTRY_NAME_HASH,
    expect: [],
    opens: [
      { fill: ENTRY_NAME_FIELD, value: 'Qwen3-27B_cp02', then: 'main .save-bar' },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: '#instance-profile-entry-rename-confirm',
      },
      {
        click: '#instance-profile-entry-rename-confirm',
        then: 'main .restart-offer [role="alert"]',
      },
      { wait: `main .restart-offer-buttons button:has-text("${DEFAULT_NAME}")` },
      { wait: `main [role="status"]:has-text("${S['instance-profile-entry-rename-not-restarted']?.split('{1}')[1]?.trim()}")` },
    ],
  },
  {
    // Brief 88 (88.21, 88.30): an id no Shadow of the profile has says so.
    name: 'shadow-entry-missing',
    set: 'session=admin',
    hash: '#/profiles/instance/coder/models/deadbeef',
    expect: [
      { selector: 'main p:has-text("deadbeef")', message: 'the missing sentence names the id (88.21)' },
    ],
    opens: [
      { wait: `main p:has-text("${S['instance-profile-entry-missing'].split('{0}')[1].split('{1}')[0].trim()}")` },
    ],
  },
  {
    // Brief 88 (88.22, 88.23, 88.30): Qwen3-27B has a Shadow in default and one in
    // coder (stub shadows=two): the note lists both, and Delete waits. Its reason
    // is no line of the bar (92.10): the Delete opens it as a tip by focus, and
    // the tip carries the words.
    name: 'model-profile-shadows',
    set: 'session=admin&shadows=two',
    hash: '#/profiles/model/Qwen3-27B',
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        selector: 'table.used-by tbody tr >> nth=1',
        message: 'the Used by table lists the Shadows, one row each (88.22, 93.2)',
      },
    ],
    opens: [{ wait: 'button#model-profile-delete[aria-disabled="true"]' }],
    focus: {
      on: '#model-profile-delete',
      then: 'main .hint-tip:has-text("' + S['model-profile-delete-blocked'] + '")',
    },
  },
  {
    // Brief 93 (93.6, 93.7): the Used by table folds at 640 px. Below it the
    // Instance profile column is hidden and each configuration's line shows its
    // profile; `modelProfileUsedByNarrow` reads the table at each width: no
    // sideways scroll, and the fold's columns.
    name: 'model-profile-used-by-fold',
    set: 'session=admin&shadows=two',
    hash: '#/profiles/model/Qwen3-27B',
    probe: 'model-profile-used-by-narrow',
    expect: [
      { selector: 'table.used-by tbody tr >> nth=1', message: 'the Used by table has its rows (93.2)' },
    ],
  },
  {
    // Brief 88 (88.22, 88.23, 88.30): the default model has no Shadow (stub
    // shadows=none): the note says no instance profile serves it, and Delete acts.
    name: 'model-profile-shadows-none',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        selector: 'main p.intro a[href="#/profiles/instance"]',
        message: 'the none sentence links the instance profiles list (88.22)',
      },
    ],
    opens: [
      { wait: `main p.intro:has-text("${S['model-profile-placement-none'].split('{0}')[0].trim()}")` },
      { wait: 'button#model-profile-delete:not([aria-disabled="true"])' },
    ],
  },
  {
    // Brief 26, slice IP6b (26.8, the brief's item 15): the confirm of a row's
    // minus, opened in place under the row of the widest model id of the pool.
    // The chain stops at the red verb: the check never removes an entry, so the
    // rows stay for every pass. The words name the row, so the group has a name
    // of its own and the question wraps at 320 px.
    name: 'instance-profile-remove',
    set: 'session=admin',
    hash: '#/profiles/instance/coder',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      {
        selector: 'main table tbody tr',
        count: 3,
        message: 'the rows are there before the minus is pressed',
      },
    ],
    opens: [
      {
        click: 'main tbody .ot-delete:not([aria-disabled="true"])',
        then: 'main [role="group"] button.danger',
      },
    ],
  },
  {
    // Brief 16, slice 17b (17b.7) as 22D4 amends it (22 D4.9, 22 D4.10): the
    // Confirm in place of the delete, opened from the Save bar's Delete, on the
    // page of the widest profile of `pool=long`, which runs nowhere (stub.py
    // answers that id with `instance` null). 22 D2.8 put the opener in a status
    // row under the heading; 22 D4.9 takes that row away and 22 D4.10 makes the
    // opener the bar's first button, a text button keeping the id the brief
    // gives it.
    name: 'server-profile-delete',
    set: 'session=admin&pool=long',
    hash: `#/profiles/server/${LONG_POOL_ID}`,
    expect: [
      { selector: '#page-heading', text: LONG_POOL_NAME },
      {
        selector: '#server-profile-delete',
        message:
          "the Save bar's Delete, offered while the profile runs nowhere",
      },
    ],
    open: {
      click: '#server-profile-delete',
      then: 'main .confirm-group',
    },
  },
  {
    // Brief 22, 22 D4.10 and 22 D4.3, as the 22D4 review's D3 asks, as 22 D4.14
    // and 22 L2.B2 (the user's ruling of 2026-11-26) amend it: the Save bar's
    // Delete of a profile an instance runs, switched off, with its reason. The
    // page of `default` is the one where the verb cannot act (stub.py answers
    // its read with `instance` "default", under `pool=long` as under every
    // pool). 22 L2.B2 takes the reason line away: the reason is a visually
    // hidden element the Delete names with aria-describedby, and the eye reads
    // it only as the floating .hint-tip, on hover and on focus, so the check
    // opens the tip with the keyboard and reads it there, at 320 px and at
    // 200 % text, where it must not push the page sideways and must stay in
    // the viewport.
    name: 'server-profile-delete-disabled',
    set: 'session=admin&key=shown&pool=long',
    hash: '#/profiles/server/default',
    expect: [
      { selector: '#page-heading', text: 'default' },
      {
        selector: '#server-profile-delete[aria-disabled="true"]',
        message:
          "the Save bar's Delete, switched off: an instance profile names the profile (26.16)",
      },
    ],
    focus: {
      on: '#server-profile-delete',
      then: 'main .hint-tip',
    },
  },
  {
    name: 'model-profiles',
    set: 'session=admin',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      { selector: '#model-profiles-filter' },
    ],
  },
  {
    // Brief 22, slice IP5, review A3 to A5: the Models list in the narrow
    // layout, its rows listed by the widest instance profile ids the pool takes
    // (stub.py `usedby=long`). The state's `probe` reads the three rules the
    // folded table owes the eye below 480 px: the engine line under each name
    // (22 D4.35, kept by IP5.1), the head of a column standing over its column
    // (22 D4.25), and a Used by id broken only at a break point of its own
    // (IP5.2, with the D4.37 rule that names it).
    name: 'model-profiles-narrow',
    set: 'session=admin&usedby=long',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main table.model-profiles tbody tr',
        message: 'a row of the Models list',
      },
    ],
    probe: 'model-profiles-narrow',
  },
  {
    // Brief 121 (MP121.1, .2, .3): the Models list with the profile Swift-Qwen4 on
    // both engines (stub.py `twoforms=one`): one row, its Engines cell a list of
    // two fixed chips. The markers hold at both widths (the Engines td is folded
    // below 480 px, MP121.3 as amended); the probe reads the header, the chips at
    // 1280 px, the muted line under the name and the delete buttons at 320 px,
    // for the rows `engineRows` names.
    name: 'model-profiles-engines',
    set: 'session=admin&engines=two&twoforms=one',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector:
          'main table.model-profiles tbody td:first-child a:text-is("Swift-Qwen4")',
        message: 'the row of Swift-Qwen4 (MP121.1)',
      },
    ],
    engineRows: { 'Swift-Qwen4': ['llama.cpp', 'Strata'] },
    probe: 'model-profiles-engines',
  },
  {
    // Brief 121 (MP121.2): llama.cpp-only rows read one chip llama.cpp, and the
    // installed Strata row `strata-a` (stub.py `stratamodels=one`, which needs
    // `engines=two` to be installed and named) reads Strata, never the id; the
    // Strata row the stub lists as not available reads it muted (the probe).
    name: 'model-profiles-engines-one',
    set: 'session=admin&engines=two&stratamodels=one',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector:
          'main table.model-profiles tbody td:first-child a:text-is("strata-a")',
        message: 'the row of strata-a (MP121.2)',
      },
      {
        // The chip's text is the span inside the li (Chip.tsx): never the id.
        selector:
          'main table.model-profiles td:nth-child(2) li:has(> span:text-is("strata"))',
        absent: true,
      },
    ],
    engineRows: {
      'Qwen3-27B': ['llama.cpp'],
      'strata-a': ['Strata'],
      'Swift-Flash-Next-Draft': ['Strata (not available)'],
    },
    probe: 'model-profiles-engines',
  },
  // Brief 121 NB8b (MP121.6 to MP121.11): the model profile page as parts. The texts are
  // literals: the strings file is the coder's, so `S[...]` would read undefined. A part is
  // `section[aria-labelledby]` holding its h2; the markers are visible at both widths.
  {
    name: 'model-profile-two-forms',
    set: 'session=admin&engines=two&twoforms=one',
    hash: '#/profiles/model/5e1a6831',
    expect: [
      { selector: 'main section[aria-labelledby] h2', text: 'Every engine' },
      { selector: 'main section[aria-labelledby] h2', text: 'llama.cpp' },
      { selector: 'main section[aria-labelledby] h2', text: 'Strata' },
      {
        selector:
          'main section[aria-labelledby]:has(h2:text-is("Every engine")) h3 button[aria-expanded="true"]:has(> span:text-is("Sampling and reasoning"))',
        message: 'the Sampling and reasoning card, open, in Every engine (MP121.7)',
      },
      {
        selector: 'main section[aria-labelledby]:has(h2:text-is("Strata")) h3',
        text: S['strata-model-files'],
      },
      { selector: 'main h3', text: 'Sampling overrides', absent: true },
      { selector: 'main p.model-profile-summary', absent: true },
      {
        selector: 'main section[aria-labelledby]:has(h2:text-is("llama.cpp")) button:has-text("Remove from llama.cpp")',
      },
      {
        selector: 'main section[aria-labelledby]:has(h2:text-is("Strata")) button:has-text("Remove from Strata")',
      },
    ],
    probe: ['model-profile-parts', 'model-profile-remove-buttons'],
    partOrder: ['Every engine', 'llama.cpp', 'Strata'],
  },
  {
    // MP121.6 (D2): one engine, a llama.cpp-only profile: no part heading, the Sampling and
    // reasoning card second, after Tags.
    name: 'model-profile-one-engine',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: 'main h3', text: 'Sampling and reasoning' },
      { selector: 'main h2', text: 'Every engine', absent: true },
      { selector: 'main h2:text-is("llama.cpp")', absent: true },
      // The Engines row alone: the Tags card draws a `ul.chips` of its own.
      { selector: 'main [data-row="engines"]', absent: true },
      { selector: 'main button', text: 'Add to Strata', absent: true },
    ],
    probe: 'model-profile-parts',
    partOrder: [],
    cardOrder: [S['model-profile-tags'], 'Sampling and reasoning'],
  },
  {
    // The clarification of 2026-12-22: a profile only Strata serves has no llama.cpp part and
    // offers no way to add one.
    name: 'model-profile-strata-only',
    set: 'session=admin&engines=two',
    hash: '#/profiles/model/strata-a',
    expect: [
      { selector: 'main section[aria-labelledby] h2', text: 'Every engine' },
      { selector: 'main section[aria-labelledby] h2', text: 'Strata' },
      { selector: 'main h2:text-is("llama.cpp")', absent: true },
      { selector: 'main h3', text: S['model-profile-assets'], absent: true },
      { selector: 'main button:has-text("llama.cpp")', absent: true },
      { selector: 'main button', text: 'Add to Strata', absent: true },
      { selector: 'main button:has-text("Remove from")', absent: true },
    ],
    probe: 'model-profile-parts',
    partOrder: ['Every engine', 'Strata'],
  },
  {
    // The mirror: a llama.cpp-only profile on a node with two engines has no Strata part (today's
    // Prepare for Strata stays until NB8c).
    name: 'model-profile-llama-only',
    set: 'session=admin&engines=two',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: 'main section[aria-labelledby] h2', text: 'Every engine' },
      { selector: 'main section[aria-labelledby] h2', text: 'llama.cpp' },
      { selector: 'main h2:text-is("Strata")', absent: true },
      { selector: 'main button', text: 'Add to Strata' },
    ],
    probe: 'model-profile-parts',
    partOrder: ['Every engine', 'llama.cpp'],
  },
  // Brief 121 NB8c (MP121.12 to MP121.15). The texts are literals, as above.
  {
    name: 'model-profile-engines-row',
    set: 'session=admin&engines=two',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: 'main ul.chips li > span:text-is("llama.cpp")' },
      { selector: 'main button', text: 'Add to Strata' },
      { selector: 'main button:has-text("Remove from")', absent: true },
      { selector: 'main h2:text-is("Strata")', absent: true },
    ],
    probe: 'model-profile-engines-row',
  },
  {
    // MP121.13: the card without the name field.
    name: 'model-profile-add-strata',
    set: 'session=admin&engines=two&scan=ready',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    probe: 'prepare-card-geometry',
    expect: [{ selector: 'main button', text: 'Add to Strata' }],
    opens: [
      { click: 'main button:has-text("Add to Strata")', then: `main :text("${S['prepare-found']}")` },
      { wait: 'main .strata-prepare:has-text("can be served by Strata too"):not(:has(input[type="text"]))' },
    ],
  },
  {
    // MP121.15: the confirm in place; the verb is never pressed.
    name: 'model-profile-remove-confirm',
    set: 'session=admin&engines=two&twoforms=one',
    hash: '#/profiles/model/5e1a6831',
    expect: [{ selector: 'main button', text: 'Remove from Strata' }],
    opens: [
      {
        click: 'main button:has-text("Remove from Strata")',
        then: 'main [role="group"]:has-text("Remove Swift-Qwen4 from Strata?") button.primary.danger:text-is("Remove")',
      },
      { wait: `main [role="group"]:has-text("Remove Swift-Qwen4 from Strata?") button:text-is("${S['confirm-cancel']}"):focus` },
    ],
  },
  {
    // MP121.14: a Strata configuration uses the profile: the Remove waits, its reason a tip.
    name: 'model-profile-remove-in-use',
    set: 'session=admin&engines=two&twoforms=used',
    hash: '#/profiles/model/5e1a6831',
    expect: [
      { selector: 'main button[aria-disabled="true"]', text: 'Remove from Strata' },
      { selector: 'main button[aria-disabled="true"]:has-text("Remove from llama.cpp")', absent: true },
    ],
    // The Remove looks disabled (aria-disabled): the click is forced, as in `instance-remove-tip-tap`.
    open: {
      click: 'main button:has-text("Remove from Strata")',
      then: 'main .hint-tip:has-text("serve it on this engine")',
      force: true,
    },
    probe: 'hint-tip-clear',
  },
  {
    // MP121.11: a profile with no form: the Notice, the Tags card, no Save bar.
    name: 'model-profile-no-engine',
    set: 'session=admin&engines=two&twoforms=none',
    hash: '#/profiles/model/5e1a6831',
    expect: [
      { selector: 'main .notice', text: "no engine's settings" },
      // SL123.7, SL123.8: the Notice links to the list; Used by sends nowhere.
      { selector: 'main .notice a[href="#/profiles/model"]', text: S['nav-model-profiles'] },
      { selector: 'section[aria-labelledby="model-profile-used-by-title"] a', absent: true },
      { selector: 'main h3', text: S['model-profile-tags'] },
      { selector: 'main h3', text: 'Sampling and reasoning' },
      { selector: 'main h2:text-is("llama.cpp")', absent: true },
      { selector: 'main h2:text-is("Strata")', absent: true },
      { selector: 'main .save-bar', absent: true },
    ],
  },
  {
    // MP121.10: the save refused for Temperature (stub `dput=422`, part model, nothing written):
    // the refusal stands under Temperature in Every engine, never inside a form.
    name: 'model-profile-sampling-refused',
    set: 'session=admin&engines=two&twoforms=one&dput=422',
    hash: '#/profiles/model/5e1a6831',
    expect: [
      {
        selector:
          'main section[aria-labelledby]:has(h2:text-is("Every engine")) fieldset:has(> legend :text-is("Temperature"))',
      },
    ],
    opens: [
      {
        fill: 'main section[aria-labelledby]:has(h2:text-is("Every engine")) fieldset:has(> legend :text-is("Temperature")) input[type="text"]',
        value: '-1',
        then: `main .save-bar button:has-text("${S['save-button']}")`,
      },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: 'main .save-bar [role="alert"]',
      },
      {
        wait: `main section[aria-labelledby]:has(h2:text-is("Every engine")) fieldset:has(> legend :text-is("Temperature")) .field-error:has-text("${fillS('api-strata-sampling-out-of-range', 'temperature', '-1')}")`,
      },
    ],
  },
  {
    // MP121.18: the save met a change to Pack folder (stub `dput=409`): the focus goes to the
    // Strata row, and the field with its clash line stands above the Save bar.
    name: 'model-profile-pack-clash',
    set: 'session=admin&engines=two&twoforms=one&dput=409&moved=0',
    hash: '#/profiles/model/5e1a6831',
    probe: 'focused-field-above-save-bar',
    expect: [{ selector: `main fieldset:has(> legend :text-is("${S['strata-model-pack']}"))` }],
    opens: [
      {
        fill: `main fieldset:has(> legend :text-is("${S['strata-model-pack']}")) input[type="text"]`,
        value: '/var/lib/private-ai/strata/packs/other',
        then: `main .save-bar button:has-text("${S['save-button']}")`,
      },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: `main fieldset:has(> legend :text-is("${S['strata-model-pack']}")) p.field-elsewhere`,
      },
    ],
  },
  {
    // Brief 31, slice B (31 B.6): the Models list with the tags of its rows
    // (stub.py `tags=long`: the Qwen3-27B row carries the 8 tags of 32
    // characters). The tags are muted text under the name at every width, so
    // the state expects the span that holds them at 1280 and 320 px.
    name: 'model-profiles-tags',
    set: 'session=admin&tags=long',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main table.model-profiles .profile-tags',
        message: 'the tags of a row',
      },
    ],
  },
  {
    // Brief 22, slice 22C1 (22 C.10a): the Models list's New model profile form,
    // opened on the file choice, so the check reads the picker, the Model file
    // combobox and its options at 320 px and at 200 % text. The stub answers the
    // folder read with the 40-character path 22 C.10a names (stub.py
    // `MODEL_FILES`), beside a model in a subfolder and a split model.
    // The opener is the + the brief names `model-profiles-new` (22 C.1a), after
    // the note under the table; `main form` is the form C.1 asks for, the page's
    // only form. The state names the opener by its id, so it fails until the
    // slice lands, as 22 C.10a asks.
    name: 'model-profiles-new',
    probe: ['start-from-stack', 'form-in-view', 'choice-centred'],
    textProbe: 'choice-centred',
    view: { form: 'main form', focus: 'first' },
    set: 'session=admin',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main #model-profiles-new',
        message:
          'the opener of the create form: the + after the note (22 C.1a)',
      },
    ],
    open: {
      click: 'main #model-profiles-new',
      then: 'main form',
    },
  },
  {
    // Brief 48, CM7b (section 3 of fe/briefs/48-downloads-and-file-delete.md):
    // the Download panel on the Models list, each state of the stub's
    // `downloads=` (stub.py). The panel is a section with its h2 and the states'
    // own controls; the check measures it at 1280 and 320 px, light and dark.
    name: 'model-profiles-download-running',
    set: 'session=admin&downloads=running',
    hash: '#/profiles/model',
    // Brief 50 (CM7f, 50.5, 50.6): the panel's surface and the bar's pixels.
    probe: 'download-paint',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main section.download-panel h2',
        text: S['downloads-title'],
      },
      { selector: 'main progress', message: 'the bar of the running job' },
    ],
  },
  {
    // Brief 50 (CM7f, section 3, 50.4): the New model profile form sending a
    // download. The stub holds the POST (`dlpost=held`); the probe presses Create
    // itself and reads Create and Cancel before the press and while it is busy.
    name: 'model-profiles-create-sending',
    probe: 'create-sending',
    set: 'session=admin&dlpost=held',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: `main form label:has-text("${S['model-source-hf']}")`,
        then: `main form input:below(label:has-text("${S['model-profile-hf-repo']}"))`,
      },
      {
        fill: `main form input:below(label:has-text("${S['model-profile-hf-repo']}"))`,
        value: 'ggml-org/gemma-3-1b-it-GGUF',
      },
      {
        click: `main form button:has-text("${S['hf-show-quants']}")`,
        then: `main form fieldset:has(legend:has-text("${S['hf-quant-legend']}"))`,
      },
      {
        click: 'main form fieldset.hf-quants label',
        then: 'main form fieldset.hf-quants input[type="radio"]:checked',
      },
      {
        fill: `main form .field:has(label:text-is("${S['model-profile-name']}")) input`,
        value: 'my-gemma',
      },
    ],
  },
  {
    // Brief 50 (CM7f, section 3, 50.1): the 202 shows the panel's start at once;
    // the first read is held (`dlread=held`), so the panel is the 202's start.
    name: 'model-profiles-create-started',
    set: 'session=admin&dlpost=accept&dlread=held',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: `main form label:has-text("${S['model-source-hf']}")`,
        then: `main form input:below(label:has-text("${S['model-profile-hf-repo']}"))`,
      },
      {
        fill: `main form input:below(label:has-text("${S['model-profile-hf-repo']}"))`,
        value: 'ggml-org/gemma-3-1b-it-GGUF',
      },
      {
        click: `main form button:has-text("${S['hf-show-quants']}")`,
        then: `main form fieldset:has(legend:has-text("${S['hf-quant-legend']}"))`,
      },
      {
        click: 'main form fieldset.hf-quants label',
        then: 'main form fieldset.hf-quants input[type="radio"]:checked',
      },
      {
        fill: `main form .field:has(label:text-is("${S['model-profile-name']}")) input`,
        value: 'my-gemma',
      },
      {
        click: '#create-button',
        then: 'main section.download-panel progress:not([value])',
      },
      {
        wait: `main section.download-panel button:has-text("${S['download-cancel']}")`,
      },
    ],
  },
  {
    // Brief 48, CM7b (48.11): a job of total 0, the bar with no value.
    name: 'model-profiles-download-starting',
    set: 'session=admin&downloads=starting',
    hash: '#/profiles/model',
    // Brief 50 (CM7f, 50.5, 50.6): the surface, and no accent in the bar.
    probe: 'download-paint',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main progress:not([value])',
        message: 'the indeterminate bar (48.11)',
      },
    ],
  },
  {
    // Brief 48, CM7b (48.15): a failed job with a long reason, the Discard
    // button beside it; the check measures the wrap at 320 px.
    name: 'model-profiles-download-failed',
    set: 'session=admin&downloads=failed',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main section.download-panel button',
        text: S['download-discard'],
      },
    ],
  },
  // Brief 99b (S8d8b, 99b.3 to 99b.7, 99b.4 and 99b.12): the offer on a done Strata
  // row whose `source` is a llama.cpp profile. Every state also runs at 200 % text
  // at 320 px (the header), so the 200 % state is each of these at that width.
  {
    name: 'prepare-copy-offer',
    set: 'session=admin&engines=two&downloads=copyfinish&copy=offer',
    hash: '#/profiles/model',
    expect: [
      { selector: 'main section.download-panel h2', text: S['prepare-panel-title'] },
      { selector: `main section.download-panel button:text-is("${S['prepare-copy-delete']}")`, text: S['prepare-copy-delete'] },
    ],
  },
  {
    name: 'prepare-copy-confirm',
    set: 'session=admin&engines=two&downloads=copyfinish&copy=offer',
    hash: '#/profiles/model',
    expect: [{ selector: `main section.download-panel button:text-is("${S['prepare-copy-delete']}")`, text: S['prepare-copy-delete'] }],
    opens: [
      // 106.16, 106.17: the question (up to its {0}) is in the group, and the offer sentence is gone.
      { click: `main section.download-panel button:text-is("${S['prepare-copy-delete']}")`, then: `main section.download-panel div[role="group"] p:has-text("${S['prepare-copy-question']?.split('{0}')[0]?.slice(0, 30) ?? 'MISSING prepare-copy-question'}")` },
      { gone: `main section.download-panel p:has-text("${S['prepare-copy-offer']?.split('{0}')[0]?.slice(0, 30) ?? 'MISSING prepare-copy-offer'}")` },
      // Brief 120 FU120.5: with the question open there is no Dismiss in the panel.
      { gone: `main section.download-panel button:text-is("${S['download-dismiss']}")` },
      // 107.7: the warning is its own strong line in the group.
      { wait: `main section.download-panel div[role="group"] p > strong:text-is("${S['prepare-copy-undone'] ?? 'MISSING prepare-copy-undone'}")` },
    ],
  },
  {
    name: 'prepare-copy-blocked',
    set: 'session=admin&engines=two&downloads=copyfinish&copy=blocked',
    hash: '#/profiles/model',
    expect: [
      { selector: `main section.download-panel p:has-text("${S['prepare-copy-blocked'].slice(0, 30)}")`, text: S['prepare-copy-blocked'].slice(0, 30) },
      { selector: `main section.download-panel button[aria-disabled="true"]:text-is("${S['prepare-copy-delete']}")`, message: 'the disabled button (99b.4)' },
    ],
  },
  {
    name: 'prepare-copy-kept',
    set: 'session=admin&engines=two&downloads=copyfinish&copy=kept',
    hash: '#/profiles/model',
    expect: [{ selector: `main section.download-panel p:has-text("${S['prepare-copy-kept'].slice(0, 26)}")`, text: S['prepare-copy-kept'].slice(0, 26) }],
  },
  {
    // Brief 113 (RA113.2): two profiles keep the copy: the sentence, then a list of the names.
    name: 'prepare-copy-kept-many',
    set: 'session=admin&engines=two&downloads=copyfinish&copy=keptmany',
    hash: '#/profiles/model',
    expect: [{ selector: `main section.download-panel p:has-text("${S['prepare-copy-kept-many']?.slice(0, 26)}")`, text: S['prepare-copy-kept-many']?.slice(0, 26) }],
    opens: [
      { wait: `main section.download-panel ul li:text-is("embed, test")` },
    ],
  },
  {
    name: 'prepare-copy-deleted',
    set: 'session=admin&engines=two&downloads=copyfinish&copy=deletedkept',
    hash: '#/profiles/model',
    expect: [{ selector: `main section.download-panel button:text-is("${S['prepare-copy-delete']}")`, text: S['prepare-copy-delete'] }],
    opens: [
      { click: `main section.download-panel button:text-is("${S['prepare-copy-delete']}")`, then: 'main section.download-panel div[role="group"]' },
      { click: `main section.download-panel div[role="group"] button:text-is("${S['confirm-delete']}")`, then: `main section.download-panel p:has-text("${S['prepare-copy-strata-kept'].slice(0, 20)}")` },
    ],
  },
  {
    // Brief 48, CM7b (48.17): a job this visit saw running turns done; the
    // check waits for the second read, then looks for the link to its profile.
    name: 'model-profiles-download-done',
    set: 'session=admin&downloads=finish',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main section.download-panel a[href^="#/profiles/model/"]',
        message: 'the link to the profile the download made (48.17)',
      },
    ],
  },
  {
    // Brief 38 (38 B.12, 38B): the Browse dialog open on the New model profile
    // form's Model file field, so the check reads the wide dialog at 320 px and
    // at 200 % text: no sideways scroll, the actions in view, the 64-character
    // file name of the stub's `long` folder wrapped. The texts are the brief's
    // (`browse-title-model`), with the English as the fallback until the key lands.
    name: 'model-browse',
    textProbe: 'dialog-text',
    set: 'session=admin',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: 'main form button:has-text("Browse")',
        then: `dialog[open] h2:has-text("${S['browse-title-model'] ?? 'Choose the model file'}")`,
      },
      {
        // The folder rows landed: the stub's long name is a radio of the list.
        wait: 'dialog[open] fieldset fieldset input[type="radio"]',
      },
    ],
  },
  {
    // Brief 38 (38 B.12a): 300 files, so the list scrolls inside the dialog; the
    // probe turns the wheel over it and reads where Choose sits.
    name: 'model-browse-many',
    set: 'session=admin&files=many',
    hash: '#/profiles/model',
    probe: 'browse-scroll',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: 'main form button:has-text("Browse")',
        then: `dialog[open] h2:has-text("${S['browse-title-model'] ?? 'Choose the model file'}")`,
      },
      { wait: 'dialog[open] .browse-list input[type="radio"]' },
    ],
  },
  {
    // Brief 38 (38 B.12, 38B): the same dialog opened from the model profile
    // page's Assets card.
    name: 'model-profile-browse',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: 'main button:has-text("Browse")',
      },
      {
        click: 'main button:has-text("Browse")',
        then: `dialog[open] h2:has-text("${S['browse-title-model'] ?? 'Choose the model file'}")`,
      },
    ],
  },
  {
    // Brief 103 (103.2, 103.6, 103.10, 103.11): the `ple` textarea holding one
    // long path (ple=1): it grows to its text, at most eight rows, and Browse
    // sits beside it at 1280 px and under it at 320 px (the probe `ple-field`).
    name: 'model-profile-ple',
    probe: 'ple-field',
    set: 'session=admin&ple=1',
    narrowHeight: 568,
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      { click: '#model-profile-assets-toggle', then: 'main textarea#model-profile-ple-control' },
    ],
  },
  {
    // Brief 103 (103.12): two long paths joined by a comma (ple=2): the second
    // part is on a wrapped line of its own, the same probe as model-profile-ple.
    name: 'model-profile-ple-two',
    probe: 'ple-field',
    set: 'session=admin&ple=2',
    narrowHeight: 568,
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      { click: '#model-profile-assets-toggle', then: 'main textarea#model-profile-ple-control' },
    ],
  },
  {
    // Brief 103 (103.7, 103.11): the Per-layer table dialog from the Assets card,
    // the same dialog checks as model-browse (no sideways scroll, actions in view).
    name: 'model-profile-ple-browse',
    textProbe: 'dialog-text',
    set: 'session=admin&ple=1',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      { click: '#model-profile-assets-toggle', then: 'main textarea#model-profile-ple-control' },
      {
        click: 'main .field:has(#model-profile-ple-control) button:has-text("Browse")',
        then: `dialog[open] h2:has-text("${S['browse-title-ple'] ?? 'Choose a per-layer table file'}")`,
      },
      { wait: 'dialog[open] fieldset fieldset input[type="radio"]' },
    ],
  },
  {
    // Brief 38 (38 S.12, 38S): the Search Hugging Face dialog on the New model
    // profile form, results showing: rows of at least 40 px, the facts wrapping
    // under the id at 320 px, the chevron at the row's end. The stub answers the
    // same three repos to any query (stub.py `HF_SEARCH`). The texts are the
    // brief's, read from the strings file.
    name: 'model-search-results',
    probe: 'search-rows',
    textProbe: 'dialog-text',
    set: 'session=admin',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: `main form label:has-text("${S['model-source-hf']}")`,
        then: `main form button:has-text("${S['hf-search-open']}")`,
      },
      {
        click: `main form button:has-text("${S['hf-search-open']}")`,
        then: `dialog[open] h2:has-text("${S['hf-search-title']}")`,
      },
      {
        fill: 'dialog[open] input[type="search"]',
        value: 'qwen3',
      },
      {
        click: `dialog[open] form[role="search"] button:has-text("${S['hf-search-button']}")`,
        then: 'dialog[open] ul button',
      },
    ],
  },
  {
    // Brief 38 (38 S.12, 38S review): the Hugging Face choice before any dialog,
    // on the create form and on the Assets card: Show quants and Search Hugging
    // Face in one wrapping row, 8 px apart (probe `search-opener`).
    name: 'model-search-opener',
    probe: 'search-opener',
    set: 'session=admin',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: `main form label:has-text("${S['model-source-hf']}")`,
        then: `main form button:has-text("${S['hf-search-open'] ?? 'Search Hugging Face'}")`,
      },
    ],
  },
  {
    // Brief 38 (38 S.12, 38S): the same dialog after a search with no match
    // (stub.py `hfsearch=empty`): the hf-search-none line, no list.
    name: 'model-search-empty',
    set: 'session=admin&hfsearch=empty',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: `main form label:has-text("${S['model-source-hf']}")`,
        then: `main form button:has-text("${S['hf-search-open']}")`,
      },
      {
        click: `main form button:has-text("${S['hf-search-open']}")`,
        then: `dialog[open] h2:has-text("${S['hf-search-title']}")`,
      },
      { fill: 'dialog[open] input[type="search"]', value: 'zzzz' },
      {
        click: `dialog[open] form[role="search"] button:has-text("${S['hf-search-button']}")`,
        then: 'dialog[open] [role="status"]:has-text("zzzz")',
      },
    ],
  },
  {
    // Brief 38 (38 S.12, 38S): the same dialog after Hugging Face's rate limit
    // (stub.py `hfsearch=ratelimited`): the refusal in the alert.
    name: 'model-search-rate-limited',
    set: 'session=admin&hfsearch=ratelimited',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: `main form label:has-text("${S['model-source-hf']}")`,
        then: `main form button:has-text("${S['hf-search-open']}")`,
      },
      {
        click: `main form button:has-text("${S['hf-search-open']}")`,
        then: `dialog[open] h2:has-text("${S['hf-search-title']}")`,
      },
      { fill: 'dialog[open] input[type="search"]', value: 'qwen3' },
      {
        click: `dialog[open] form[role="search"] button:has-text("${S['hf-search-button']}")`,
        then: 'dialog[open] [role="alert"]',
      },
    ],
  },
  {
    // Brief 38 (38 S.12, 38S): step 2 of the dialog, a result pressed and its
    // quants read (stub.py `HF_FILES`): the Back button, the repo h3 with its
    // link, the quant radios and the actions at 320 px.
    name: 'model-search-quants',
    set: 'session=admin',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: `main form label:has-text("${S['model-source-hf']}")`,
        then: `main form button:has-text("${S['hf-search-open']}")`,
      },
      {
        click: `main form button:has-text("${S['hf-search-open']}")`,
        then: `dialog[open] h2:has-text("${S['hf-search-title']}")`,
      },
      { fill: 'dialog[open] input[type="search"]', value: 'qwen3' },
      {
        click: `dialog[open] form[role="search"] button:has-text("${S['hf-search-button']}")`,
        then: 'dialog[open] ul button',
      },
      {
        click: 'dialog[open] ul li:first-child button',
        then: `dialog[open] fieldset:has(legend:has-text("${S['hf-quant-legend']}"))`,
      },
    ],
  },
  {
    // Brief 22, slice 22C2 (22 C.10a): the New model profile form on the
    // Hugging Face choice, with a repo listed, so the check reads the repo
    // field, the Show quants button and the quants fieldset of 12 radios (one
    // of them split in 3 parts, one under 0.1 GiB, one llama.cpp's default) at
    // 320 px and at 200 % text, where 22 P.12 asks that they wrap with no
    // sideways scroll. The stub answers the listing (stub.py `HF_FILES`).
    // The chain is the opener, the radio, the repo written, Show quants: the
    // keys the steps name are the ones 22 P.12 adds, so a missing key names a
    // control of the text "undefined" and the state fails, as it asks.
    name: 'model-profiles-new-hf',
    set: 'session=admin',
    hash: '#/profiles/model',
    // 22C2 review D1: the expect list is read on the loaded page, before the
    // chain runs (rendered() then the opens below), so the quants fieldset is
    // not here yet: the chain's last step awaits it (22 P.9).
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: `main form label:has-text("${S['model-source-hf']}")`,
        then: `main form input:below(label:has-text("${S['model-profile-hf-repo']}"))`,
      },
      {
        fill: `main form input:below(label:has-text("${S['model-profile-hf-repo']}"))`,
        value: 'ggml-org/gemma-3-1b-it-GGUF',
      },
      {
        click: `main form button:has-text("${S['hf-show-quants']}")`,
        then: `main form fieldset:has(legend:has-text("${S['hf-quant-legend']}"))`,
      },
    ],
  },
  {
    // Brief 38 (38 F.1, F.11, 38F): the Assets card with the three pickers at
    // rest: the stub's profile names a projector and a draft model outside the
    // folder, so both show their kept line. No sideways scroll at 320 px, and
    // the three pickers' spacing is the designer's to read (38 F.11).
    name: 'model-profile-pickers',
    // 80.4b (ruled keep): Browse stays on its own line under each combobox, not
    // beside it, beside the picker spacing `picker-spacing` pins.
    probe: ['picker-spacing', 'browse-under'],
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: 'main fieldset:has(legend:has-text("MMProj")) input[type="radio"]',
      },
      { wait: 'main fieldset:has(legend:has-text("Draft model")) input[type="radio"]' },
    ],
  },
  {
    // Brief 38 (38 F.2, 38F): Browse on the projector picker: the dialog lists
    // the two projector files (stub.py `MODEL_FILES`), one with a 64-character
    // name that wraps at 320 px.
    name: 'model-profile-mmproj-browse',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: 'main button:has-text("Browse"):has-text("MMProj")',
      },
      {
        click: 'main button:has-text("Browse"):has-text("MMProj")',
        then: `dialog[open] h2:has-text("${S['browse-title-mmproj'] ?? 'Choose the projector file'}")`,
      },
      { wait: 'dialog[open] .browse-list input[type="radio"]' },
    ],
  },
  {
    // Brief 39 (DL1.3 to DL1.5), as brief 49 (CM7e, section 3) rewrites it: the
    // Assets card with the draft's None picked (the stub's default draft is
    // `draft=file`, so "A model file" is already checked and would not change),
    // so its changed bar sits beside its picker; the Model file field is found by
    // its combobox's label (it has no legend and no radio group any more).
    name: 'model-profile-picker-geometry',
    probe: 'picker-geometry',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: 'main fieldset:has(> legend :text-is("Draft model")) input[type="radio"]',
      },
      {
        click: `main fieldset:has(> legend :text-is("Draft model")) label:has-text("${S['model-source-none']}")`,
        then: 'main .source-picker.changed',
      },
    ],
  },
  {
    // Brief 50 (CM7f, 50.11): the picker geometry with a drafter picked. The
    // Draft model picker takes a drafter file of the stub's folder (stub.py,
    // 46.1) other than the saved draft, so its box is marked changed, its lowest
    // lines are Browse and the filled status line, and the probe's DL1.3 check
    // reads the bar against the legend and the lowest visible line.
    name: 'model-profile-picker-drafter',
    probe: 'picker-geometry',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: 'main .source-picker:has(legend:has-text("Draft model")) input[role="combobox"]',
      },
      {
        fill: 'main .source-picker:has(legend:has-text("Draft model")) input[role="combobox"]',
        value: 'Qwen3-27B-mtp',
        then: 'main [role="option"]:has-text("Qwen3-27B-mtp")',
      },
      {
        click: 'main [role="option"]:has-text("Qwen3-27B-mtp")',
        then: 'main .source-picker.changed',
      },
    ],
  },
  {
    // Brief 50 (CM7f review D1, the designer's check50b): the held profile with
    // the Assets card closed, Save pressed with only the Jinja edited: the
    // refusal opens the card, and its error line must clear the Save bar at
    // 320 x 568 (the probe reads it after the refusal).
    name: 'model-profile-download-held-closed',
    probe: 'held-geometry',
    set: 'session=admin&main=repo&projector=url&draft=repo',
    narrowHeight: 568,
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        fill: '#model-profile-chat-template-kwargs-control',
        value: '{"enable_thinking":true}',
      },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: 'main [role="alert"]',
      },
    ],
  },
  {
    // Brief 100 (M36b review): the model's own MTP head checked at arrival, the
    // Draft group on, and the `ple` field; a refused save focuses the radio.
    name: 'model-profile-mtp-head',
    set: 'session=admin&draft=mtp&mtp=1&ple=1&draftput=model-profile-bad-source',
    narrowHeight: 568,
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: `main fieldset:has(> legend :text-is("Draft model")) input[type="radio"]:checked`,
      },
      { wait: `main p.after-radios:has-text("${(S['draft-mtp-hint'] ?? 'draft-mtp-hint').slice(0, 30)}")` },
      { wait: 'main textarea#model-profile-ple-control' },
    ],
  },
  {
    // Brief 100: heads offered, a drafter file saved: three radios, file checked.
    name: 'model-profile-mtp-offered',
    set: 'session=admin&mtp=1',
    narrowHeight: 568,
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: `main p.after-radios:has-text("${(S['draft-mtp-hint'] ?? 'draft-mtp-hint').slice(0, 30)}")`,
      },
    ],
  },
  {
    // Brief 49 (CM7e, section 3): a profile holding downloads the page no longer
    // offers: the main model's hf-repo (stub.py `main=repo`), the projector's
    // mmproj-url (`projector=url`) and the draft's hf-repo-draft (`draft=repo`).
    // The Assets card shows the notice of the main model and the two held lines,
    // with their wrap read at 320 px by the sideways-scroll check of every state.
    name: 'model-profile-download-held',
    set: 'session=admin&main=repo&projector=url&draft=repo',
    narrowHeight: 568,
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: `main p.notice:has-text("${(S['model-source-download'] ?? 'model-source-download').slice(0, 30)}")`,
      },
      {
        wait: `main fieldset:has(> legend :text-is("MMProj")) p.after-radios:has-text("${(S['mmproj-download-dropped'] ?? 'mmproj-download-dropped').slice(0, 30)}")`,
      },
      {
        wait: `main fieldset:has(> legend :text-is("Draft model")) p.after-radios:has-text("${(S['draft-download-dropped'] ?? 'draft-download-dropped').slice(0, 30)}")`,
      },
      // Brief 50 (CM7f, section 3): only the Jinja edited, then the refused save
      // (no Model file, the main model is held): the focus goes to the box.
      {
        fill: '#model-profile-chat-template-kwargs-control',
        value: '{"enable_thinking":true}',
      },
      {
        click: `main .save-bar button:has-text("${S['save-button']}")`,
        then: 'main [role="alert"]',
      },
    ],
    probe: 'held-geometry',
  },
  {
    // Brief 51 (CM7h, 51.1, 51.2, 51.10): a profile holding a model-url and no
    // model: the notice leads the picker's box and the Remove button follows it,
    // the URL wrapped inside the notice at 320 px and no sideways scroll.
    name: 'model-profile-other-held',
    set: 'session=admin&main=url',
    narrowHeight: 568,
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: `main p.notice:has-text("${S['model-source-other'].slice(0, 30)}")`,
      },
      {
        wait: `main .source-picker > button.secondary:has-text("${S['model-source-other-remove'].replace('{0}', 'model-url')}")`,
      },
    ],
  },
  {
    // Brief 51 (CM7h, 51.3): the same profile after Remove: the notice turns into
    // the removed text, the box is marked changed and the Remove button is gone.
    name: 'model-profile-other-removed',
    set: 'session=admin&main=url',
    narrowHeight: 568,
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: `main p.notice:has-text("${S['model-source-other'].slice(0, 30)}")`,
      },
      {
        click: `main .source-picker > button.secondary:has-text("${S['model-source-other-remove'].replace('{0}', 'model-url')}")`,
        then: 'main .source-picker.changed',
      },
      {
        gone: `main .source-picker > button.secondary:has-text("${S['model-source-other-remove'].replace('{0}', 'model-url')}")`,
      },
      {
        wait: `main p.notice:has-text("${S['model-source-other-removed'].split('{1}')[0].replace('{0}', 'model-url')}")`,
      },
    ],
  },
  {
    // Brief 46 (19e-A, 46.9): the default profile's plain draft, kept as saved;
    // its line sits under the draft's box, the Assets card opened by its toggle.
    name: 'model-profile-draft-plain-kept',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      { click: '#model-profile-assets-toggle', then: 'main fieldset:has(> legend .field-label:text-is("Draft model")) input[type=radio]' },
    ],
  },
  {
    // Brief 43 section 5: the card's n-gram groups as read (42 NG.12, 43.4). The
    // card is open by default (the cards' state starts open in each run).
    name: 'model-profile-ngram',
    probe: 'ngram',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [{ wait: '#model-profile-spec-type\\:ngram-mod-control' }],
  },
  {
    name: 'model-profile-ngram-ticked',
    probe: 'ngram',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      { click: '#model-profile-spec-type\\:ngram-simple-control', then: '#model-profile-group-ngram-simple-fields:not([hidden])' },
    ],
  },
  {
    // 43 3 and 43 8: an unknown entry's note and box, and the refusal of it.
    name: 'model-profile-ngram-unknown',
    probe: 'ngram',
    set: 'session=admin&spec=unknown&specput=1',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      { click: '#model-profile-spec-type\\:ngram-simple-control', then: '#model-profile-group-ngram-simple-fields:not([hidden])' },
      { click: 'main .save-bar button.primary', then: '#model-profile-spec-type\\:ngram-foo-error' },
    ],
  },
  {
    // 43 8: a range failure on a hidden field, its group shown, the focus on the box.
    name: 'model-profile-ngram-hidden-error',
    probe: 'ngram',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      { click: '#model-profile-spec-type\\:ngram-simple-control', then: '#model-profile-group-ngram-simple-fields:not([hidden])' },
      { click: '#model-profile-spec-ngram-simple-size-n-box', then: '#model-profile-spec-ngram-simple-size-n-control:not(:disabled)' },
      { fill: '#model-profile-spec-ngram-simple-size-n-control', value: '0', then: '#model-profile-spec-ngram-simple-size-n-control' },
      { click: '#model-profile-spec-type\\:ngram-simple-control', then: '#model-profile-spec-type\\:ngram-simple-control[aria-expanded="false"]' },
      { click: 'main .save-bar button.primary', then: '#model-profile-spec-ngram-simple-size-n-error' },
    ],
  },
  {
    // Brief 22 (22 E.8, 22E): the stub's profile names a model outside the
    // folder's list, so with the Assets card open the picker shows the saved
    // path with `model-file-kept` under it.
    name: 'model-profile-source-kept',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-assets-toggle',
        then: `main p:has-text("${(S['model-file-kept'] ?? 'model-file-kept').slice(0, 30)}")`,
      },
    ],
  },
  {
    // Brief 22, slice 22D4 (22 D4.1, 22 D4.4) as 22 IP5.3 amends it: the Models
    // list with the confirm row of a profile no instance profile lists open. The
    // pool at rest has profiles the stub's `usedBy` leaves empty (stub.py
    // `MODEL_PROFILES`), so their − can act with no set beyond the session. The
    // row's − has an id the page draws from
    // React's own counter (no id of the brief), so the state names it by the
    // cell's box: the − that can act carries no `aria-disabled`. Its confirm is
    // a `tr` of the table, its group named by the list's question.
    // 22C1 review D3: the list's + for a new profile (22 C.1) carries `ot-add`
    // too and sits after the table, so both selectors are scoped to `tbody`,
    // which holds the rows' − only.
    name: 'model-profiles-delete',
    set: 'session=admin',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main tbody .ot-add:not([aria-disabled="true"])',
        message: 'the − of a switched-off row (22 D4.1)',
      },
    ],
    open: {
      click: 'main tbody .ot-add:not([aria-disabled="true"])',
      then: 'main tr.confirm-row [role="group"]',
    },
  },
  {
    // Brief 48, CM7c (48 section 3, the state `model-profiles-delete-files`):
    // the list's confirm with the profile's linked files, the fieldset between
    // the question and the buttons. The check measures the confirm row in the
    // table's scroll box at 320 px.
    name: 'model-profiles-delete-files',
    probe: 'in-use-list',
    set: 'session=admin&linked=mixed',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main tbody .ot-add:not([aria-disabled="true"])',
        message: 'the − of a row that can act (22 D4.1)',
      },
    ],
    open: {
      click: 'main tbody .ot-add:not([aria-disabled="true"])',
      then: 'main tr.confirm-row fieldset.delete-files',
    },
  },
  {
    // Brief 22, slice 22D4 (22 D4.2, 22 D4.3) as 22 IP5.3 amends it: the − that
    // cannot act, with its reason open. The pool at rest has profiles an instance
    // profile lists, so their − are `aria-disabled` and keep the focus; the
    // keyboard reaches one and the
    // reason shows under it. The tip is what the check reads: at 320 px and at
    // 200 % text it must not push the page sideways.
    name: 'model-profiles-delete-tip',
    set: 'session=admin',
    hash: '#/profiles/model',
    expect: [
      { selector: '#page-heading', text: S['model-profiles-title'] },
      {
        selector: 'main .ot-add[aria-disabled="true"]',
        message:
          'the − of a row an instance profile uses, blocked but focusable',
      },
    ],
    focus: {
      on: 'main .ot-add[aria-disabled="true"]',
      then: 'main .hint-tip',
    },
  },
  {
    // Brief 22, slice IP5 (IP5.4, IP5.5): the page of a model profile. The
    // state line's switch, the state line's words and the four placement cards
    // are gone, so the marker the check reads is the note the page puts under
    // the head, beside the first card (IP5.5). The key is IP5.8's new one, so
    // the state fails until the slice lands, as it asks.
    //
    // IP5 retires two states of earlier slices and moves two: 16 17d's
    // model-profiles-restart-offer and 24 A2's model-profile-switch, whose
    // switch the slice removes, and 19 19 G.4's model-profile-blocks and 21
    // section 7's model-profile-placement, whose cards brief 26 gives to the
    // instance profile's entry page: IP6c (R14) moved those two below, beside
    // the entry page's own state.
    name: 'model-profile',
    set: 'session=admin&used=2&shadows=two',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: 'h3', text: S['model-profile-assets'] },
      {
        selector: 'main p.intro',
        text: `${S['model-profile-used-by-intro']}`,
        message:
          'the intro of the Used by section, which says where the placement is set (93.2)',
      },
    ],
    // Brief 108b (DB108b.1): the model profile page's selects take the Default box.
    probe: 'default-box',
  },
  {
    // Brief 22, slice IP5 (IP5.6), as 22 L2.B2 keeps it: the page of a model
    // profile an instance profile lists, whose Save bar Delete cannot act. The
    // stub answers the read with usedBy naming the instance profile (stub.py,
    // `used=1`, and `shadows=two`), so the Delete is `aria-disabled` and keeps the
    // focus, and its reason, `model-profile-delete-blocked` (88.22: a model
    // profile with Shadows cannot be deleted), the text the check reads at 320 px
    // and at 200 % text, shows as the floating tip.
    name: 'model-profile-delete-tip',
    set: 'session=admin&used=1&shadows=two',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        selector: '#model-profile-delete[aria-disabled="true"]',
        message: "the Save bar's Delete of a model an instance profile uses",
      },
    ],
    focus: {
      on: '#model-profile-delete',
      then: 'main .hint-tip',
    },
  },
  {
    name: 'model-profile-open',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: 'h3', text: S['model-profile-assets'] },
    ],
    // H10 (brief 08 section 4): the page with its jump list opened, and H11a:
    // with the Assets card opened too, so the check sees the rows behind the
    // disclosure. The jump toggle is display: none from 1280 px, where the
    // list shows whatever its class, so a state click is only taken where it
    // is visible.
    click: ['#model-profile-jump-toggle', '#model-profile-assets-toggle'],
  },
  {
    // Brief 22, slice 22D (22 D.1 and 22 D.2) as 22D4 amends it (22 D4.10): the
    // Confirm in place of the delete, opened from the Save bar's Delete, on the
    // page of a model profile no instance profile lists (stub.py's document
    // reads `usedBy` empty, and answers the DELETE with 204, IP5.6). 22 D2.2
    // put the opener in the
    // status row under the summary line; 22 D4.9 takes that row away and 22
    // D4.10 makes the opener the bar's first button, a text button keeping the
    // id the brief gives it.
    name: 'model-profile-delete',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        selector: '#model-profile-delete',
        message:
          "the Save bar's Delete, offered while no instance profile lists the model",
      },
    ],
    open: {
      click: '#model-profile-delete',
      // The Confirm group, named by its question: `main [role="group"]` alone
      // is not the page's only group (every Field is a `fieldset`), so the
      // marker asks for the group holding the question's text.
      then: `main [role="group"]:has(p:has-text("${DELETE_QUESTION}"))`,
    },
  },
  {
    // Brief 48, CM7c (48 section 3, the state `model-profile-delete-files`):
    // the Save bar's confirm with the linked files. The check measures the bar
    // at 320 px, where it is not sticky below 512 px of height.
    name: 'model-profile-delete-files',
    probe: 'in-use-list',
    set: 'session=admin&linked=mixed',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        selector: '#model-profile-delete',
        message:
          "the Save bar's Delete, offered while no instance profile lists the model",
      },
    ],
    open: {
      click: '#model-profile-delete',
      then: '.save-bar fieldset.delete-files',
    },
  },
  {
    // Brief 48, CM7d (48 section 3, the state `model-profile-origin`): the
    // origin row of the head, after Used by (48.34).
    name: 'model-profile-origin',
    probe: 'origin-button-room',
    textProbe: 'origin-button-room',
    set: 'session=admin&origin=set',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: 'dl.assets dt', text: S['model-profile-origin'] },
    ],
  },
  {
    // Brief 48, CM7d (48.37): a 96-character repo wraps in its dd at 320 px,
    // with no sideways scroll (the state's every width, every theme).
    name: 'model-profile-origin-long',
    set: 'session=admin&origin=long',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: 'dl.assets dt', text: S['model-profile-origin'] },
      { selector: 'dl.assets dd a', text: 'ggml-org/' + 'x'.repeat(87) },
    ],
  },
  {
    name: 'model-profile-missing',
    set: 'session=admin',
    hash: `#/profiles/model/${MISSING_ID}`,
    expect: [
      { selector: '#page-heading', text: S['model-profile-heading'] },
      { selector: 'p', text: S['model-profile-gone'] },
    ],
  },
  {
    // Brief 26, slice IP6c (26.9, 26.10, 26.11, and the IP6c review's R14): the
    // entry page of one model of one instance profile, at rest. The head is the
    // h1 of the model id; the cards are the placement cards IP5 took off the
    // model page (26.10); the Save bar of 26.11 ends the form. The GPU card's
    // intro is the entry's own sentence (86.22b); the sentence naming the
    // server profile its devices come from sits in the Common card as the
    // devices hint:
    name: 'instance-profile-entry',
    set: 'session=admin',
    hash: ENTRY,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      // Brief 86 (86.27): the Common card is the first card, before GPU
      // distribution, so the first h3 of the page is its heading.
      {
        selector: 'main h3 >> nth=0',
        text: S['instance-profile-entry-common-card'],
        message: 'the Common card is the first card of the entry (86.21)',
      },
      { selector: 'h3', text: S['model-profile-gpu-distribution'] },
      {
        selector: '#instance-profile-entry-split a',
        message:
          'the split paragraph of 85.3 links the model profile and the instance profile',
      },
      {
        selector: 'main div.intro > p',
        text: S['instance-profile-entry-gpu-intro'].replace(
          '{0}',
          S['instance-profile-entry-gpu-intro-link'],
        ),
        message: 'the GPU card intro of the entry (86.22b, the link of 87.22)',
      },
      {
        selector: 'section.card:has(h3#model-profile-card-common) #model-profile-gpu-devices-hint',
        text: S['instance-profile-entry-devices-of'].replace('{0}', ENTRY_SERVER),
        message:
          'the sentence naming the server profile the devices come from sits' +
          ' in the Common card',
      },
      {
        selector: 'main .save-bar button',
        text: S['save-button'],
        message: "the Save bar's Save changes of 26.11",
      },
    ],
    // Brief 108b (DB108b.1): the Hardware config and KV cache cards are opened, then the
    // probe `default-box` finds a `default` option or a ticked box over an enabled control.
    // The card memory outlives a state's first theme, so a card may already be open:
    // every folded card is opened by script, then the two are awaited open.
    opens: [
      {
        script: () => {
          for (const b of document.querySelectorAll('main h3 button[aria-expanded="false"]')) b.click()
        },
      },
      { wait: `main button[aria-expanded="true"]:has(> span:text-is("${S['model-profile-hardware-config']}"))` },
      { wait: `main button[aria-expanded="true"]:has(> span:text-is("${S['model-profile-kv-cache']}"))` },
    ],
    probe: ['common-order', 'default-box', 'default-words-fit'],
    textProbe: 'default-words-fit',
  },
  {
    // Brief 122 (AR122.1, AR122.2): the configuration page of a llama.cpp model whose architecture the
    // installed llama.cpp does not know (stub `arch=unknown`): one muted line under the summary.
    name: 'instance-profile-entry-arch-unknown',
    set: 'session=admin&arch=unknown',
    hash: ENTRY,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        selector: `#instance-profile-entry-summary + p.muted:has-text("${S['model-profile-arch-unknown']?.split('{0}')[0]}")`,
        message: 'the line is the next element after the summary (AR122.2)',
      },
    ],
    probe: 'entry-arch-unknown-line',
  },
  {
    // Brief 86 (86.27, 86d): the entry's first model of the stub's `coder`
    // profile. Its Common card holds the context field (86.21).
    name: 'instance-profile-entry-common',
    set: 'session=admin',
    hash: '#/profiles/instance/coder/models/Qwen3.6-35B-A3B-UD-Q4_K_XL',
    expect: [
      {
        selector:
          'section.card:has(h3#model-profile-card-common) [id^="model-profile-ctx-size-control"]',
        message: 'the context field sits in the Common card (86.21)',
      },
    ],
    probe: 'common-order',
  },
  {
    // Brief 94 (section 6): the entry's "MoE cache CPU share" row, with the MoE
    // cache off (the stub's entry holds no moe-cache-mib), so the off note shows
    // under the field (94.4).
    name: 'instance-profile-entry-share',
    set: 'session=admin',
    hash: '#/profiles/instance/default/models/' + MODEL_PROFILE_ID,
    expect: [
      {
        selector: 'main',
        text: S['model-profile-moe-cache-share'],
        message: 'the MoE cache CPU share row of the entry (94.1)',
      },
      {
        selector: 'main',
        text: S['model-profile-moe-cache-share-off'],
        message: 'the off note under the share while the MoE cache is off (94.4)',
      },
    ],
  },
  {
    // Brief 94 (section 6): the share typed as 2, refused on the client with the
    // error under the field (94.5).
    name: 'instance-profile-entry-share-error',
    set: 'session=admin',
    hash: '#/profiles/instance/default/models/' + MODEL_PROFILE_ID,
    expect: [
      {
        selector: '#model-profile-moe-cache-cpu-share-control',
        message: 'the MoE cache CPU share field of the entry (94.1)',
      },
    ],
    opens: [
      // 108b: the share is unset in the stub, so its Default box is ticked over a disabled input.
      {
        click: '#model-profile-moe-cache-cpu-share-box',
        then: '#model-profile-moe-cache-cpu-share-control:enabled',
      },
      {
        fill: '#model-profile-moe-cache-cpu-share-control',
        value: '2',
        then: `main p:has-text("${S['field-error-share']}")`,
      },
    ],
  },
  {
    // Brief 95 (section 5): the MoE cache is editable; typing 512 takes the share's
    // off note away before any Save (95.6).
    name: 'instance-profile-entry-moe-cache',
    set: 'session=admin',
    hash: '#/profiles/instance/default/models/' + MODEL_PROFILE_ID,
    expect: [
      {
        selector: '#model-profile-moe-cache-mib-control',
        message: 'the MoE cache field of the entry is enabled (95.1)',
      },
      {
        selector: 'main',
        text: S['model-profile-moe-cache-share-off'],
        message: 'the share off note shows while the MoE cache is blank (94.4)',
      },
    ],
    opens: [
      { click: '#model-profile-moe-cache-mib-box', then: '#model-profile-moe-cache-mib-control:enabled' },
      { fill: '#model-profile-moe-cache-mib-control', value: '512' },
      {
        gone: '#model-profile-moe-cache-cpu-share-off',
      },
    ],
  },
  {
    // Brief 95 (section 5): a cache of 512 under split mode tensor shows the tensor
    // note under the cache field (95.7).
    name: 'instance-profile-entry-moe-cache-tensor',
    set: 'session=admin',
    hash: '#/profiles/instance/default/models/' + MODEL_PROFILE_ID,
    expect: [
      {
        selector: '#model-profile-moe-cache-mib-control',
        message: 'the MoE cache field of the entry (95.1)',
      },
    ],
    opens: [
      { click: '#model-profile-moe-cache-mib-box', then: '#model-profile-moe-cache-mib-control:enabled' },
      { fill: '#model-profile-moe-cache-mib-control', value: '512' },
      {
        script: () => {
          const sel = document.getElementById('model-profile-split-mode-control')
          const set = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set
          set.call(sel, 'tensor')
          sel.dispatchEvent(new Event('change', { bubbles: true }))
        },
      },
      { wait: `main p:has-text("${S['model-profile-moe-cache-tensor-note']}")` },
    ],
  },
  {
    // Brief 95 (section 5): a typed -1 is refused on the client with the minimum
    // under the cache field (95.4).
    name: 'instance-profile-entry-moe-cache-error',
    set: 'session=admin',
    hash: '#/profiles/instance/default/models/' + MODEL_PROFILE_ID,
    expect: [
      {
        selector: '#model-profile-moe-cache-mib-control',
        message: 'the MoE cache field of the entry (95.1)',
      },
    ],
    opens: [
      { click: '#model-profile-moe-cache-mib-box', then: '#model-profile-moe-cache-mib-control:enabled' },
      { fill: '#model-profile-moe-cache-mib-control', value: '-1' },
      {
        // A number field shows its minimum error on Save, not while typing.
        click: `main button:has-text("${S['save-button']}")`,
        then: `main p:has-text("${S['field-error-number-min'].split('{0}')[0]}")`,
      },
    ],
  },
  {
    // Brief 87 (87.25, 87c): the GPU card's intro link opens the Common card and
    // takes the focus to its first GPU checkbox, which is in the viewport. The
    // Common card is folded first, so the link has something to open; the probe
    // reads the focus where the page stands after the link's click.
    name: 'instance-profile-entry-gpu-link',
    set: 'session=admin',
    hash: ENTRY,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        script: () => {
          for (const b of document.querySelectorAll('h3#model-profile-card-common button'))
            if (b.getAttribute('aria-expanded') === 'true') b.click()
        },
      },
      { wait: 'main h3#model-profile-card-common button[aria-expanded="false"]' },
      {
        click: `main div.intro button.text-link:has-text("${S['instance-profile-entry-gpu-intro-link']}")`,
        then: 'main h3#model-profile-card-common button[aria-expanded="true"]',
      },
    ],
    probe: 'gpu-link-focus',
  },
  {
    // Brief 86 (86.28 to 86.31, 86e): the copy control of the entry page. The
    // `coder` profile lists two other entries, so the control is drawn; its
    // button opens the panel with the note, and Replace takes the first other
    // entry's settings into the form and says so.
    name: 'instance-profile-entry-copy',
    set: 'session=admin',
    hash: '#/profiles/instance/coder/models/Qwen3.6-35B-A3B-UD-Q4_K_XL',
    expect: [
      {
        selector: `main button:has-text("${S['instance-profile-entry-copy-open']}")`,
        message: 'the copy control is drawn on the entry (86.28)',
      },
    ],
    opens: [
      {
        click: `main button:has-text("${S['instance-profile-entry-copy-open']}")`,
        then: `main p:has-text("${S['instance-profile-entry-copy-note']}")`,
      },
      {
        click: `main button:has-text("${S['instance-profile-entry-copy-button']}")`,
        then: `main [role="status"]:has-text("${S['instance-profile-entry-copy-done'].split('{0}')[1]}")`,
      },
    ],
  },
  {
    // Brief 86 (86.32, 86.36, 86e): the same page with the copy's source gone
    // (`copygone=1`): Replace says the entry is no longer listed, and the panel
    // stays open.
    name: 'instance-profile-entry-copy-gone',
    set: 'session=admin&copygone=1',
    hash: '#/profiles/instance/coder/models/Qwen3.6-35B-A3B-UD-Q4_K_XL',
    expect: [
      {
        selector: `main button:has-text("${S['instance-profile-entry-copy-open']}")`,
        message: 'the copy control is drawn on the entry (86.28)',
      },
    ],
    probe: 'copy-panel-box',
    opens: [
      {
        click: `main button:has-text("${S['instance-profile-entry-copy-open']}")`,
        then: `main p:has-text("${S['instance-profile-entry-copy-note']}")`,
      },
      {
        click: `main button:has-text("${S['instance-profile-entry-copy-button']}")`,
        then: `main [role="status"]:has-text("${S['api-no-instance-profile-model'].split('{0}')[1]}")`,
      },
    ],
  },
  {
    // Brief 19, 19 G.4 and 19 G.5, on the entry page since brief 26 IP6c (R14):
    // the same page with the split in the file's mode and a ratio the facts read
    // projects to block counts (stub.py `split=layer`, and the model-info read
    // with 64 blocks), so the GPU rows carry a block number field, a range
    // slider, and the range and share text beside them, under the budget line.
    // The text is the budget's sentence up to its `{0}`, whose places come from
    // the facts read.
    name: 'model-profile-blocks',
    set: 'session=admin&split=layer',
    hash: ENTRY,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: 'p', text: BUDGET },
      { selector: 'input[type="range"]' },
    ],
  },
  {
    // Brief 21, section 7, on the entry page since brief 26 IP6c (R14): the
    // Tensor placement card with three rules (the stub answers `ot=1`): the
    // experts of a run of layers on the CPU, the embedding table on a GPU, and a
    // hand-written pattern no kind owns, so a Custom row with its Pattern input
    // shows. The marker is the legend of the last rule; the device read's as-of
    // line is waited for, the rule selects list the probe's GPUs.
    name: 'model-profile-placement',
    set: 'session=admin&ot=1',
    hash: ENTRY,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: 'p', text: AS_OF },
      { selector: 'legend', text: RULE3 },
    ],
  },
  {
    // Brief 23 (23 K.10, K1's state): the model profile page with Collapse all
    // pressed, so the check reads every card closed (each toggle
    // `aria-expanded="false"`, the status line `cards-all-collapsed`) at 320 px
    // and at 200 % text, where the toggles wrap their titles with no sideways
    // scroll. The keys are K1's, so until they land the button's text is
    // "undefined" and the chain finds nothing, as it asks.
    name: 'model-profile-collapsed',
    set: 'session=admin',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: `main [role="group"] button:has-text("${S['cards-collapse-all']}")`,
        then: `main [role="group"] [role="status"]:has-text("${S['cards-all-collapsed']}")`,
      },
    ],
  },
  {
    // Brief 23 (23 K.17, K2's state): the server profile page with Collapse all
    // pressed, the same markers as `model-profile-collapsed`, so the check reads
    // the five cards closed at 320 px and at 200 % text. The keys are K1's, and
    // the group is K2's: until it stands on this page the click finds nothing.
    name: 'server-profile-collapsed',
    set: 'session=admin&key=shown',
    hash: '#/profiles/server/default',
    expect: [{ selector: '#page-heading', text: 'default' }],
    opens: [
      {
        click: `main [role="group"] button:has-text("${S['cards-collapse-all']}")`,
        then: `main [role="group"] [role="status"]:has-text("${S['cards-all-collapsed']}")`,
      },
    ],
  },
  {
    // Brief 17 U17e.11: the server profile page with Web UI unticked and Max
    // models edited, then Resources collapsed: the edited field is marked
    // (`.field.changed`), and the closed card's toggle reads its count.
    name: 'server-profile-changed',
    set: 'session=admin&key=shown',
    hash: '#/profiles/server/default',
    expect: [{ selector: '#page-heading', text: 'default' }],
    opens: [
      {
        click: `main label:has-text("${S['server-web-ui-toggle']}")`,
        then: 'main .field.changed',
      },
      {
        click: 'main fieldset:has([id$="-ModelsMax-control"]) label.check',
        then: 'main [id$="-ModelsMax-control"]:not([disabled])',
      },
      {
        fill: '[id$="-ModelsMax-control"]',
        value: '2',
        then: 'main fieldset.field.changed:has([id$="-ModelsMax-control"])',
      },
      {
        click: 'main [id$="-resources-card-toggle"]',
        then: `main [id$="-resources-card-toggle"]:has-text("${S['card-changed'].replace('{0}', '1')}")`,
      },
    ],
  },
  {
    // Brief 41 (F1.5 to F1.8): the model profile page after a save met a change
    // elsewhere. stub.py `conflict=1` answers the PUT 409
    // model-profile-changed-elsewhere and moves the document (`moved=1`): the
    // model file and Chat kwargs both changed there. The chain picks another
    // model file (the picker's clash line, D1) and types Chat kwargs (a field's
    // clash line), then saves: the page reads again, keeps both edits and shows
    // each fresh value under its field with Use this value, the bar's alert
    // naming both fields.
    name: 'model-profile-rebased',
    // 80.4a: the changed-elsewhere value reflows inside the line (no sideways, no
    // overflow, and it wraps at 320 px) beside the clash geometry `clash-geometry` pins.
    probe: ['clash-geometry', 'elsewhere-wrap'],
    set: 'session=admin&conflict=1&moved=0',
    hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      { click: '#model-profile-assets-toggle', then: 'main input[role="combobox"]' },
      {
        fill: 'main input[role="combobox"]',
        value: 'DeepSeek',
        then: 'main [role="option"]:has-text("DeepSeek")',
      },
      {
        click: 'main [role="option"]:has-text("DeepSeek")',
        then: '#model-profile-chat-template-kwargs-control',
      },
      {
        fill: '#model-profile-chat-template-kwargs-control',
        value: '{"enable_thinking":true}',
        then: 'main .save-bar',
      },
      {
        click: 'main .save-bar button.primary',
        then: '#model-profile-chat-template-kwargs-elsewhere',
      },
      { wait: `main .save-bar [role="alert"]:has-text("${S['save-rebased-clash']?.split('{0}')[0]}")` },
    ],
  },
  {
    // Brief 41 (F1.6, D1): the entry page after a save met a change elsewhere,
    // the clash on the GPUs fieldset. stub.py `conflict=1` answers the PUT 409
    // stale-revision and moves the entry to device ROCm0 (`moved=1`); the chain
    // unticks the last GPU and saves, so the fieldset ends with its clash line
    // and Use this value.
    name: 'instance-profile-entry-rebased',
    probe: 'clash-geometry',
    set: 'session=admin&conflict=1&moved=0',
    hash: ENTRY,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-gpu-devices input[type="checkbox"]:checked >> nth=-1',
        then: 'main fieldset.field.changed',
      },
      {
        click: 'main .save-bar button.primary',
        then: '#model-profile-device-elsewhere',
      },
    ],
  },
  {
    // Brief 23 (23 K.18, K1's state): the entry page, the same markers.
    name: 'instance-profile-entry-collapsed',
    set: 'session=admin',
    hash: ENTRY,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: `main [role="group"] button:has-text("${S['cards-collapse-all']}")`,
        then: `main [role="group"] [role="status"]:has-text("${S['cards-all-collapsed']}")`,
      },
    ],
  },
  {
    // Brief 67 (DV2, DV.9): a checked GPU outside the server profile's set. The
    // server profile names ROCm0 and Gone0 (`devices=pick`), the entry CUDA0 and
    // ROCm0, so CUDA0 is outside and its note sits in the GPUs fieldset.
    name: 'instance-profile-entry-devices-outside',
    set: 'session=admin&devices=pick',
    hash: ENTRY,
    probe: 'gpu-label-centres',
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        // 67 DC.8: the outside CUDA0 row names the card from the node's probe.
        selector: 'ul.gpu-rows li:has(#model-profile-gpu-box-CUDA0) span.gpu-label',
        text: 'NVIDIA GeForce RTX 5080',
        message:
          "the outside CUDA0 row's label span holds the stub's CUDA0 product name" +
          ' (67 DC.1, DC.8); the row has no name or no span.gpu-label until the slice lands.',
      },
      {
        selector: '#model-profile-gpu-devices p.notice',
        // 67 DB.12: the note of Part C, its `{0}` and `{1}` filled; Gone0 is
        // the set id the probe does not list, so it is marked (67 DB.9).
        text: `${S['instance-profile-entry-gpu-outside-note']}`
          .replaceAll('{0}', 'CUDA0')
          .replaceAll('{1}', 'ROCm0, Gone0 (not detected)'),
        message:
          'the outside note of the entry, filled with the outside GPU and the' +
          " server profile's set (67 DV.5, amended by 67 DB.12); reads" +
          ' "undefined" until the key lands.',
      },
    ],
  },
  {
    // Brief 67 (DV2, DV.9): no GPU checked on the entry (`edevice=none` drops its
    // device, split and tensor split), the server profile names ROCm0 and Gone0:
    // the default line of the GPUs fieldset names them (67 DV.1).
    name: 'instance-profile-entry-gpu-default',
    set: 'session=admin&devices=pick&edevice=none',
    hash: ENTRY,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        // 67 DB.12: the line is `#model-profile-gpu-default`, at body colour (no
        // `muted`), and Gone0 is marked as not detected (67 DB.9).
        selector: '#model-profile-gpu-devices #model-profile-gpu-default',
        text: `${S['instance-profile-entry-gpu-default-set']}`.replace(
          '{0}',
          'ROCm0, Gone0 (not detected)',
        ),
        message:
          "the default line of the GPUs fieldset, filled with the server profile's" +
          ' set (67 DV.1, amended by 67 DB.12); reads "undefined" until the key' +
          ' lands.',
      },
    ],
  },
  {
    // Brief 67 (DV2b, DB.12): the server profile runs on the CPU (`devices=cpu`
    // sets its Devices to none), and the entry checks CUDA0 and ROCm0: both are
    // outside, so the CPU note names them, and the list holds only the entry's
    // own GPUs.
    name: 'instance-profile-entry-devices-cpu',
    set: 'session=admin&devices=cpu',
    hash: ENTRY,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        selector: '#model-profile-gpu-devices p.notice',
        text: `${S['instance-profile-entry-gpu-outside-note-cpu']}`.replaceAll(
          '{0}',
          'CUDA0, ROCm0',
        ),
        message:
          'the cpu note of the entry, its `{0}` filled twice with the two checked' +
          ' GPUs (67 DB.4, DB.12); reads "undefined" until the key lands.',
      },
      {
        selector: '#model-profile-gpu-devices time',
        message: 'the as-of line under the CPU server profile (69 DV.1, DV.10).',
      },
      {
        selector: 'ul.gpu-rows span.gpu-label',
        text: S['instance-profile-entry-gpu-outside'],
        absent: true,
        message: 'no row carries the outside words under the CPU (69 DV.4, DV.10).',
      },
    ],
    probe: 'gpu-memory-indent',
  },
  {
    // Brief 69 (FG1, FG.4): the entry page with the page's text at 200 % in a
    // window of 720 px or more: the GPU list keeps at least 45 % of its field.
    name: 'instance-profile-entry-gpus-200',
    set: 'session=admin',
    hash: ENTRY,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      { selector: '#model-profile-gpu-devices ul.gpu-rows' },
    ],
    probe: 'field-control-room',
  },
  {
    // Brief 67 (DV2b, DB.12): the CPU server profile and an entry with no GPU
    // checked: the default line reads the cpu sentence, in body colour.
    name: 'instance-profile-entry-devices-cpu-empty',
    set: 'session=admin&devices=cpu&edevice=none',
    hash: ENTRY,
    expect: [
      { selector: '#page-heading', text: MODEL_PROFILE_ID },
      {
        selector: '#model-profile-gpu-devices #model-profile-gpu-default',
        text: `${S['instance-profile-entry-gpu-default-cpu']}`,
        message:
          'the default line of the GPUs fieldset under the CPU server profile' +
          ' (67 DB.2, DB.12); reads "undefined" until the key lands.',
      },
    ],
  },
  {
    // Brief 17 (17 U17e.16): the entry page, one GPU unchecked, Context size
    // edited, and the GPU card collapsed: its GPUs and Context size are marked,
    // and the closed card's toggle reads its count.
    name: 'instance-profile-entry-changed',
    set: 'session=admin',
    hash: ENTRY,
    expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }],
    opens: [
      {
        click: '#model-profile-gpu-box-CUDA0',
        then: 'main #model-profile-gpu-devices.field.changed',
      },
      {
        fill: '#model-profile-ctx-size-control',
        value: '2048',
        then: 'main .field.changed:has(#model-profile-ctx-size-control)',
      },
      {
        click: `main h3 button:has-text("${S['instance-profile-entry-common-card']}")`,
        then: `main h3 button:has-text("${S['instance-profile-entry-common-card']} ${S['card-changed'].replace('{0}', '2')}")`,
      },
    ],
  },
  {
    // Brief 102 (102.8 to 102.10, section 7.3 state 1): a Strata instance with
    // the 40-character id, its page: the engine line, the port note under the
    // address line with the Gateway link, a Start button, and no "gone" notice.
    name: 'instance-strata-page',
    set: 'session=admin&engines=two&list=many',
    hash: `#/instances/${MANY_ID}`,
    expect: [
      { selector: 'main', text: 'Strata instance', message: 'the engine line says Strata (102.8)' },
      { selector: `main p:has-text("${S['instance-strata-port-note']}")`, message: 'the port note (102.10)' },
      { selector: 'main a[href="#/settings/gateway"]', message: 'the Gateway link of the note (98.9)' },
      { selector: `main button:text-is("${S['run-start']}")`, message: 'a Start button' },
      { selector: 'main', text: S['instance-gone'], absent: true, message: 'no instance-gone notice' },
    ],
  },
  {
    // Brief 102 (section 7.3 state 2): a Strata instance that failed: the reason
    // line, Restart, the engine line, and the boot toggle named for Strata (102.9).
    name: 'instance-strata-failed',
    set: 'session=admin&engines=two&list=one&instengine=strata&inst=failed&failure=line',
    hash: '#/instances/default',
    expect: [
      { selector: 'main p.instance-failure span.mono', text: FAILURE_LINE, message: 'the reason line' },
      { selector: `main button:text-is("${S['run-restart']}")`, message: 'a Restart button' },
      { selector: 'main', text: 'Strata instance', message: 'the engine line says Strata (102.8)' },
      { selector: 'main', text: 'start Strata when the system starts', message: 'the boot toggle says Strata (102.9)' },
    ],
  },
  {
    // Brief 102 (section 7.3 state 3): the tiles of the list with the Strata row
    // last: four tiles, Strata named in the fourth, llama.cpp in the first.
    name: 'instances-strata-tiles',
    probe: 'strata-tile-mark',
    set: 'session=admin&engines=two&list=many',
    hash: '#/',
    expect: [
      { selector: 'li.tile', count: 4, message: 'four tiles' },
      { selector: 'li.tile:nth-child(4):has-text("Strata instance")', message: 'the fourth tile says Strata (102.8)' },
      { selector: 'li.tile:nth-child(1):has-text("llama.cpp instance")', message: 'the first tile says llama.cpp (102.8)' },
    ],
  },
  {
    // Brief 102 (section 7.3 state 4): a realistic pair, llama.cpp default and
    // the Strata row 0f902a3d at :8580 (stub list=strata): two tiles, Strata second.
    name: 'instances-strata-pair',
    probe: 'strata-tile-mark',
    set: 'session=admin&engines=two&list=strata',
    hash: '#/',
    expect: [
      { selector: 'li.tile', count: 2, message: 'two tiles' },
      { selector: 'li.tile:nth-child(2):has-text("Strata instance")', message: 'the second tile says Strata (102.8)' },
    ],
  },
  {
    // Brief 102 (section 7.3 state 5): the stopped Strata row 0f902a3d, removable:
    // Remove last in its run row, as on a llama.cpp row (17c.6a).
    name: 'instance-strata-remove',
    set: 'session=admin&engines=two&list=strata&removable=1',
    hash: '#/instances/0f902a3d',
    expect: [
      { selector: 'main', text: 'Strata instance', message: 'the engine line says Strata (102.8)' },
      { selector: 'main .run-actions button', count: 4, message: 'Start, Stop, Restart and the remove verb, last (17c.6a)' },
      { selector: 'main .run-remove', message: 'the remove verb' },
    ],
  },
  {
    // Brief 96 (96.22, state 1): the Configurations table of coder with one
    // disabled entry (stub disabled=one, the Shadow 9c0d1e2f): the Enabled
    // column, one Off word, and no all-disabled line. The probe reads the table.
    name: 'ip-enabled-table',
    set: 'session=admin&disabled=one',
    hash: '#/profiles/instance/coder',
    probe: 'instance-profile-models-narrow',
    expect: [
      { selector: '#page-heading', text: 'coder' },
      { selector: `main th:has-text("${S['instance-profile-models-column-enabled']}")` },
      {
        selector: 'main tbody tr[data-enabled="false"]',
        count: 1,
        message: 'one switched-off row, the disabled entry (96.2; its Off word is hidden below 480 px, 96.10)',
      },
      {
        selector: `main p:has-text("${S['instance-profile-models-all-disabled']}")`,
        absent: true,
        message: 'the all-disabled line is absent while one entry is on (96.4)',
      },
    ],
  },
  {
    // Brief 96 (96.22, state 2): every entry of default disabled (stub
    // disabled=all): the all-disabled line shows under the table.
    name: 'ip-enabled-all-off',
    set: 'session=admin&disabled=all',
    hash: '#/profiles/instance/default',
    probe: 'instance-profile-models-narrow',
    expect: [
      { selector: '#page-heading', text: 'default' },
      { selector: `main p:has-text("${S['instance-profile-models-all-disabled']}")`, count: 1 },
    ],
  },
  {
    // Brief 96 (96.22, state 3): from state 1, the enabled switch of the first
    // row (on a running instance, the stub's write answers running) is clicked:
    // the "is disabled." status and the Restart offer show.
    name: 'ip-enabled-offer',
    set: 'session=admin&disabled=one',
    hash: '#/profiles/instance/coder',
    probe: 'instance-profile-models-narrow',
    expect: [{ selector: '#page-heading', text: 'coder' }],
    opens: [
      { wait: 'main tbody tr' },
      {
        click: `main tbody tr:nth-child(1) [role="switch"]`,
        then: `main p[role="status"]:has-text("${S['instance-profile-model-disabled-done']?.split('{0}')[1]}")`,
      },
      { wait: `main button:has-text("${S['restart-offer-button']?.split('{0}')[0]}")` },
    ],
  },
  {
    // Brief 96 (96.22, state 4): the entry page of a disabled entry (stub
    // disabled=one): the Enabled field, its Off word, and the hint and the note.
    name: 'entry-enabled',
    set: 'session=admin&disabled=one',
    hash: '#/profiles/instance/coder/models/9c0d1e2f',
    probe: 'instance-profile-entry-name-field',
    expect: [
      { selector: `main label:has-text("${S['instance-profile-entry-enabled-label']}")` },
      { selector: `main .field-control:has-text("${S['instance-profile-model-enabled-off']}")` },
      { selector: `main p:has-text("${S['instance-profile-model-enabled-hint']}")` },
      { selector: `main p:has-text("${S['instance-profile-entry-enabled-note']}")` },
    ],
  },
  {
    // Brief 96 (96.22, state 5): the model profile whose Used by lists one
    // disabled configuration (stub shadows=two, disabled=one): the (disabled) tag.
    name: 'used-by-disabled',
    set: 'session=admin&shadows=two&disabled=one',
    hash: '#/profiles/model/Qwen3-27B',
    probe: 'model-profile-used-by-narrow',
    expect: [
      { selector: 'table.used-by tbody tr >> nth=1', message: 'the Used by table has its rows (93.2)' },
      { selector: `table.used-by td a:has-text("${S['instance-profile-model-disabled-tag']}")` },
    ],
  },
  {
    name: 'about',
    // 18 AN.2 and AN.3: the framework's version and the operating system, read
    // again at every arrival, in one list of two rows. The host's engines and
    // GPUs are the node page's now (18 AN.8), not this page's.
    set: 'session=admin',
    hash: '#/about',
    expect: [
      { selector: '#page-heading', text: S['about-title'] },
      { selector: 'dl.assets', count: 1 },
      { selector: 'button', text: S['page-copy'] },
    ],
  },
  {
    name: 'node',
    // 18 AN.8, in 79 NM.1's order: the host's top list, then the System
    // section, then the `node-gpus` heading with one block per GPU, then the
    // Hugging Face account, and last the `node-engines`
    // heading with one list per engine. The stub's node has one engine and
    // three GPUs: five `dl.assets`.
    set: 'session=admin&node=ok',
    hash: '#/node',
    expect: [
      { selector: '#page-heading', text: HOST },
      { selector: 'h2', text: S['node-engines'] },
      { selector: 'h2', text: S['node-gpus'] },
      { selector: 'dl.assets', count: 5 },
      // 64 LO.2: the host list's last pair is the Gateway row, Stopped with the
      // stub's default gateway (installed, inactive).
      { selector: 'dl.assets:first-of-type dt:last-of-type', text: S['node-gateway'] },
      { selector: 'dl.assets:first-of-type dd:last-of-type', text: S['instance-state-inactive'] },
      { selector: 'button', text: S['page-copy'] },
    ],
  },
  {
    // 64 LO.3: the gateway is not installed (stub.py `settings=nogateway`), so
    // its row reads the muted not-installed word, and the list stays five.
    name: 'node-no-gateway',
    set: 'session=admin&node=ok&settings=nogateway',
    hash: '#/node',
    expect: [
      { selector: '#page-heading', text: HOST },
      { selector: 'dl.assets', count: 5 },
      { selector: 'dl.assets:first-of-type dd.muted', text: S['node-gateway-not-installed'] },
    ],
  },
  {
    // 64 LO.4: the gateway read answers 503 (stub.py `settings=down`), while
    // /api/node answers, so the row reads the muted failed word and the page
    // renders whole.
    name: 'node-gateway-failed',
    set: 'session=admin&node=ok&settings=down',
    hash: '#/node',
    expect: [
      { selector: '#page-heading', text: HOST },
      { selector: 'dl.assets', count: 5 },
      { selector: 'dl.assets:first-of-type dd.muted', text: S['node-gateway-failed'] },
    ],
  },
  {
    // Brief 24 (24 A5.1, A5.2, A10.1), as brief 70 (MT.3, MT.7) revises it and
    // brief 79 (NM.6, NM.12): the node page's Usage section in probe mode
    // (`metrics=nvidia`: the stub's metrics cards, none of them with a
    // reading), the probe's three rows (two identical cards and the first seen
    // again by Vulkan, the last with a long name), each a label, the used text
    // and a meter, with the probe's line before the rows and the page's Read at
    // line with its Read again, so the check reads the meter's fill against its
    // track in both themes and the rows at 320 px and 200 % text.
    // Brief 52 (52.7): the line says the figure is the probe's, not a live
    // reading, before the rows. Brief 79 (NM.6): the rows read used of total,
    // the widest one at 2524 of 32624.
    name: 'node-gpu-memory',
    set: 'session=admin&node=ok&probe=node&metrics=nvidia',
    hash: '#/node',
    expect: [
      { selector: '#page-heading', text: HOST },
      { selector: 'h2', text: S['node-usage-title'] },
      {
        selector: 'p',
        text: S['node-gpu-memory-probed'].split('{0}')[0],
        message: 'the probe line (its words before {0})',
      },
      {
        selector: 'p',
        text: S['node-memory-used'].split('{1}')[0].replace('{0}', '2524'),
        message: 'the widest probe row reads its used MiB of the total (79 NM.6)',
      },
      { selector: '[role="meter"]', count: 3 },
      {
        selector: `main button:has-text("${S['read-again']}")`,
        message: 'Read again, under the heading, beside the Read at line',
      },
    ],
  },
  {
    // Brief 52 (52.12), as brief 130 (NC130.16) revises it: node=live with
    // `metrics=live`, the stub's three metrics cards of the host, each with its
    // Use and Memory tiles beside the CPU's and the RAM's.
    name: 'node-gpu-memory-live',
    set: 'session=admin&node=live&metrics=live',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['node-usage-title'] },
      { selector: 'h2', text: S['node-gpus'] },
      { selector: '.metric', count: 8, message: 'CPU, RAM and two tiles a card' },
    ],
  },
  {
    // Brief 52 (52.12), as brief 70 (MT.3, MT.6) revises it and brief 79
    // (NM.2, NM.3, NM.12): node=mixed with `metrics=live`, the stub's metrics
    // cards: the R9700 with a reading and two with no source, whose words stand
    // in their blocks' muted dds (NC130.19).
    name: 'node-gpu-memory-mixed',
    set: 'session=admin&node=mixed&metrics=live',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['node-usage-title'] },
      { selector: '.metric', count: 6, message: 'CPU, RAM, the three Use tiles and the one Memory tile' },
      {
        selector: 'dd',
        text: S['node-gpu-memory-no-source'],
        count: 2,
        message: 'the no-source sentence in each of the two blocks (79 NM.3)',
      },
    ],
  },
  {
    // Brief 52 (52.12), as brief 70 (MT.3, MT.7) revises it and brief 79
    // (NM.7, NM.12): node=readfailed with `metrics=live` and the probe: the
    // stub's three metrics cards whose read failed, so the Usage section says
    // the one sentence, the failure and the probe's figures together, before
    // the probe's rows; the failure sentence alone is gone.
    name: 'node-gpu-memory-read-failed',
    set: 'session=admin&node=readfailed&probe=node&metrics=live',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['node-usage-title'] },
      {
        selector: 'p',
        text: S['node-gpu-memory-probed-read-failed'].split('{0}')[0],
        message: 'the one sentence, before the probe rows (79 NM.7)',
      },
      {
        selector: 'p',
        text: S['node-gpu-memory-live-failed'],
        absent: true,
        message: 'the failure sentence alone is gone (79 NM.7)',
      },
      { selector: '[role="meter"]', count: 3 },
    ],
  },
  {
    name: 'node-down',
    // 18 AN.13: the manager did not answer, so `os`, `vulkan` and `gpus` are
    // null: the top and the engine lists stay (2) and the notice says why.
    set: 'session=admin&node=down',
    hash: '#/node',
    expect: [
      { selector: '#page-heading', text: HOST },
      { selector: 'dl.assets', count: 2 },
      { selector: 'p', text: S['node-info-unavailable'] },
    ],
  },
  {
    name: 'node-long',
    // 18 AN.14: the widest the page takes, 32 GPUs of 256 unbroken characters
    // and a host name of 253. Every text has to break inside its block: the
    // check's own scrollWidth read, and the 200 % text pass, prove no sideways
    // scroll at 320 px. Brief 70 (MT.3) and brief 79 (NM.2, NM.12):
    // `metrics=long` gives the stub's 32 metrics cards, each at a row's PCI
    // address, a live reading: 66 tiles, every block's text inside its column.
    set: 'session=admin&node=long&metrics=long',
    hash: '#/node',
    expect: [
      { selector: '#page-heading', text: HOST },
      { selector: 'h2', text: S['node-gpus'] },
      { selector: 'h3', count: 32, message: 'one heading per GPU row' },
      { selector: '.metric', count: 66, message: 'CPU, RAM and two tiles a card' },
    ],
  },
  {
    // Brief 70 (MT.9) and brief 130 (NC130.26): the observer down
    // (`metrics=down`, `history=down`): the System section says so with the
    // probe's rows and no poll runs, with no tile and no link to a metric.
    name: 'node-usage-unavailable',
    set: 'session=admin&metrics=down&history=down&probe=node',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['node-usage-title'] },
      { selector: 'p', text: S['node-usage-unavailable'] },
      // 138 SP138.10: no Speeds section and no live row.
      { selector: 'main li.speed', absent: true },
      { selector: 'main a[href="#/speeds"]', absent: true },
      { selector: 'main .usage-updated', absent: true },
      { selector: '[role="meter"]', count: 3, message: 'the probe rows' },
      { selector: '.metric', absent: true },
      { selector: 'a[href^="#/metrics"]', absent: true },
    ],
  },
  {
    // Brief 33, slice E1 (fe/briefs/33-hf-account.md, section 3 and 8): the
    // Hugging Face section of the node page, one state per row of its table. The
    // section sits after the host list; its h2 is the marker. `hf=` sets the
    // account (stub.py `hf_account`).
    name: 'hf-none',
    set: 'session=admin&node=ok&hf=none',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['hf-title'] },
      { selector: 'main p', text: S['hf-none'] },
    ],
  },
  {
    name: 'hf-unconfigured',
    set: 'session=admin&node=ok&hf=unconfigured',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['hf-title'] },
      { selector: 'main p', text: S['hf-not-configured'] },
    ],
  },
  {
    // 33 E1.3 and the 96-character name of section 8: the name breaks
    // inside its mono span at 320 px, no sideways scroll.
    name: 'hf-ok',
    set: 'session=admin&node=ok&hf=ok',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['hf-title'] },
      { selector: 'main p', text: 'Connected as' },
      { selector: 'main button', text: S['hf-disconnect'] },
    ],
  },
  {
    name: 'hf-refresh',
    set: 'session=admin&node=ok&hf=refresh',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['hf-title'] },
      { selector: 'main time' },
      { selector: 'main p', text: 'no longer renews' },
    ],
  },
  {
    name: 'hf-expired',
    set: 'session=admin&node=ok&hf=expired',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['hf-title'] },
      { selector: 'main p', text: S['hf-expired'] },
    ],
  },
  {
    // 33 E1.4: the manager did not answer; the section says the client words.
    name: 'hf-down',
    set: 'session=admin&node=ok&hf=down',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['hf-title'] },
      { selector: 'main p', text: S['api-client-unavailable'] },
    ],
  },
  {
    // 33 E2.2 and section 8: a pending flow of this session, the Waiting panel
    // with the long address and code (320 px: they break, no sideways scroll).
    name: 'hf-pending',
    set: 'session=admin&node=ok&hf=pending',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['hf-title'] },
      { selector: 'h3', text: S['hf-wait-title'] },
      { selector: 'main a', text: 'https://huggingface.co/device-auth/' },
      { selector: 'main strong', text: 'ABCDEFGH-IJKLMNOP' },
    ],
  },
  {
    // 33 E2.10: another session's flow: its words, no code, no Connect.
    name: 'hf-other',
    set: 'session=admin&node=ok&hf=other',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['hf-title'] },
      { selector: 'main p', text: S['hf-flow-other'] },
    ],
  },
  {
    // 33 E3 (section 8): a refused repo on the New model profile form: the alert
    // and the gated line after Show quants (stub.py `hffiles=refused`).
    name: 'hf-repo-refused',
    set: 'session=admin&hffiles=refused',
    hash: '#/profiles/model',
    expect: [{ selector: '#page-heading', text: S['model-profiles-title'] }],
    opens: [
      { click: 'main #model-profiles-new', then: 'main form' },
      {
        click: `main form label:has-text("${S['model-source-hf']}")`,
        then: `main form input:below(label:has-text("${S['model-profile-hf-repo']}"))`,
      },
      {
        fill: `main form input:below(label:has-text("${S['model-profile-hf-repo']}"))`,
        value: 'ggml-org/gemma-3-1b-it-GGUF',
      },
      {
        click: `main form button:has-text("${S['hf-show-quants']}")`,
        then: `main form p.hf-gated a:has-text("${S['hf-repo-account']}")`,
      },
    ],
  },
  {
    // 33 E1.6: Disconnect asks in place, the confirm under the buttons.
    name: 'hf-disconnect-ask',
    set: 'session=admin&node=ok&hf=ok',
    hash: '#/node',
    expect: [
      { selector: 'h2', text: S['hf-title'] },
      { selector: 'main button', text: S['hf-disconnect'] },
    ],
    open: {
      click: 'main button:has-text("' + S['hf-disconnect'] + '")',
      then: '#confirm-cancel',
    },
  },
  {
    name: 'loading-node',
    // 18 AN.9 (17a): the node read held, the session answering, so the page is
    // the skeleton of its first read: six lines, the loading text in the DOM
    // and out of sight.
    set: 'session=admin&load=slow',
    hash: '#/node',
    hold: true,
    expect: [
      { selector: '#page-heading', text: S['nav-this-node'] },
      { selector: 'main .skeleton', count: 6 },
      { selector: '[role="status"]' },
      { selector: '.visually-hidden' },
    ],
  },
  {
    name: 'settings-network',
    // Brief 36 (36 NS3.6 to NS3.8), as 68 GQ.11 revises it: the Network page
    // read: two sections, the web UI's address then the instances' range
    // (the gateway's section moved to the Gateway page), one (default) mark
    // on the range; the Settings group is in the nav, Network its current
    // page.
    set: 'session=admin&settings=ok',
    hash: '#/settings/network',
    expect: [
      { selector: '#page-heading', text: S['settings-network-title'] },
      { selector: 'main h2', count: 2 },
      // 57 WA.1: the sections are fields now (no dl remains: a count here is
      // a minimum, so the absence is Vitest's, SettingsWebMove57).
      { selector: 'main fieldset', count: 3 },
    ],
  },
  {
    name: 'settings-network-nav',
    // 36 NS3.1, NS3.2, NS3b.1, as 78 GN.4 revises it: the Settings group with
    // its two entries (the Gateway link moved under the node's name), Network
    // current on the page; below 960 px the menu is opened first.
    set: 'session=admin&settings=ok',
    hash: '#/settings/network',
    menu: true,
    expect: [
      { selector: '#nav-settings', text: S['nav-settings'] },
      { selector: '#nav-settings + ul a', count: 2 },
      {
        selector: 'nav a[aria-current="page"][href="#/settings/network"]',
        count: 1,
      },
    ],
  },
  {
    name: 'loading-settings-network',
    // 36 NS3.5: the read held: the h1, the hidden status and the skeleton of
    // three lines, no section yet.
    set: 'session=admin&settings=ok&load=slow',
    hash: '#/settings/network',
    hold: true,
    expect: [
      { selector: '#page-heading', text: S['settings-network-title'] },
      { selector: 'main .skeleton', count: 3 },
      { selector: '[role="status"]' },
      { selector: '.visually-hidden' },
    ],
  },
  {
    name: 'settings-network-failed',
    // 36 NS3.11: the manager did not answer: the Message and Read again.
    set: 'session=admin&settings=down',
    hash: '#/settings/network',
    expect: [
      { selector: '#page-heading', text: S['settings-network-title'] },
      { selector: 'main p', text: S['api-client-unavailable'] },
      { selector: `main button:has-text("${S['read-again']}")`, count: 1 },
    ],
  },
  {
    name: 'settings-network-no-gateway',
    // 62 GE.7 (replacing 36 NS3.10): the gateway is not installed: the page
    // has no gateway section at all, its two h2 Web UI and Instances, and
    // (62 GE.2, GE.3) the nav has no Gateway entry. The absent markers are read
    // after networkidle, so the nav's read has answered.
    set: 'session=admin&settings=nogateway',
    hash: '#/settings/network',
    expect: [
      { selector: 'main h2', count: 2 },
      // `absent` reads any match, so the third h2 is named by its index.
      { selector: 'main h2 >> nth=2', absent: true },
      { selector: 'main h2', text: S['settings-web-title'] },
      { selector: 'main h2', text: S['settings-instances-title'] },
      { selector: 'main fieldset', count: 2 },
      { selector: 'main', text: S['settings-gateway-not-installed'], absent: true },
      { selector: 'nav a[href="#/settings/gateway"]', absent: true },
    ],
  },
  {
    name: 'nav-no-gateway-menu',
    // 62 GE.3, GE.5, as 78 GN.2 amends it: no gateway on the node: the
    // Settings group holds Network and System only, in the open menu below
    // 960 px and in the column above, and the node's nested list (the stub
    // default has one instance, so the list exists) holds no Gateway link.
    set: 'session=admin&settings=nogateway',
    hash: '#/settings/network',
    menu: true,
    expect: [
      { selector: '#nav-settings', text: S['nav-settings'] },
      { selector: 'ul[aria-labelledby="nav-settings"] a', count: 2 },
      { selector: 'ul[aria-labelledby="nav-settings"] a >> nth=2', absent: true },
      { selector: 'nav a[href="#/settings/gateway"]', absent: true },
      { selector: `${NAV_HOST} a[href="#/settings/gateway"]`, absent: true },
      {
        selector: 'nav a[aria-current="page"][href="#/settings/network"]',
        count: 1,
      },
    ],
  },
  {
    name: 'nav-gateway-under-node',
    // 78 GN.1, GN.5: the Gateway link under the node's name, the stub default
    // (gateway installed): the first item of the node's nested list, the
    // current page on #/settings/gateway, the node link not current, and the
    // Settings group holds Network and System only.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    menu: true,
    expect: [
      {
        selector: `${NAV_HOST} li:first-child > a[href="#/settings/gateway"]`,
        text: S['nav-node-gateway'],
        count: 1,
      },
      {
        selector: 'nav a[aria-current="page"][href="#/settings/gateway"]',
        count: 1,
      },
      { selector: 'nav a#nav-host[aria-current]', absent: true },
      { selector: 'ul[aria-labelledby="nav-settings"] a', count: 2 },
    ],
  },
  {
    name: 'nav-gateway-under-node-menu',
    // 78 GN.8: the same as `nav-gateway-under-node` in the open menu below
    // 960 px.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    menu: true,
    expect: [
      {
        selector: `${NAV_HOST} li:first-child > a[href="#/settings/gateway"]`,
        text: S['nav-node-gateway'],
        count: 1,
      },
      {
        selector: 'nav a[aria-current="page"][href="#/settings/gateway"]',
        count: 1,
      },
      { selector: 'nav a#nav-host[aria-current]', absent: true },
      { selector: 'ul[aria-labelledby="nav-settings"] a', count: 2 },
    ],
  },
  {
    name: 'settings-network-refused',
    // 36 NS3.9: a refused range: Unknown for the value and the Notice, with
    // the icon, after the list. NS3b.10: the Notice's gap under the list.
    set: 'session=admin&settings=refused',
    hash: '#/settings/network',
    probe: 'notice-spacing',
    expect: [
      { selector: 'main h2', count: 2 },
      { selector: 'main .notice', count: 1 },
      { selector: 'main .notice svg.icon', count: 1 },
      // 55 NS4c.2: the refused range is the field's text, its Notice inside
      // the fieldset.
      { selector: 'main fieldset .notice', count: 1 },
      { selector: '#settings-range-control[value="23700-23620"]', count: 1 },
    ],
  },
  {
    name: 'settings-network-edit',
    // 55 NS4c.2, NS4c.3: the two fields as loaded: the range at its default
    // (box ticked, input disabled with the default), both Saves aria-disabled.
    // 68 GQ.11: the gateway's controls left the page.
    set: 'session=admin&settings=ok',
    hash: '#/settings/network',
    expect: [
      { selector: 'main fieldset', count: 3 },
      { selector: '#settings-range-box:checked', count: 1 },
      { selector: '#settings-range-control:disabled[value="23620-23699"]', count: 1 },
      { selector: 'main button[aria-disabled="true"][id$="-save"]', count: 2 },
    ],
  },
  {
    name: 'settings-gateway-saved',
    // 55 NS4c.6, as 68 GQ.1 moves the section to the Gateway page and GQ.7
    // gives its answer: a running gateway saved on a new port: the status
    // says it is restarting with the new settings.
    set: 'session=admin&settings=gwlocal&settingsput=ok',
    hash: '#/settings/gateway',
    expect: [{ selector: '#gateway-settings-port-control', count: 1 }],
    opens: [
      { fill: '#gateway-settings-port-control', value: '23610', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: `main p[role="status"]:has-text("${S['settings-gateway-settings-saved-restarting'].slice(0, 30)}")` },
    ],
  },
  {
    name: 'settings-network-range-refused',
    // 55 NS4c.7: a range holding the web UI's port: the refusal under the
    // field, the input marked and focused.
    set: 'session=admin&settings=ok&settingsput=hold',
    hash: '#/settings/network',
    expect: [{ selector: 'main fieldset', count: 3 }],
    opens: [
      { click: '#settings-range-box', then: '#settings-range-control:enabled' },
      { fill: '#settings-range-control', value: '23590-23610', then: '#settings-range-save:not([aria-disabled])' },
      { click: '#settings-range-save', then: '#settings-range-error' },
      { wait: '#settings-range-control[aria-invalid="true"]:focus' },
    ],
  },
  {
    name: 'settings-gateway-unavailable',
    // 55 NS4c.7, NS4c.11, as 68 GQ.1 moves the section: a long IPv6 address
    // refused: the text wraps in the control column, no sideways scroll at
    // 320 px.
    set: 'session=admin&settings=ok&settingsput=unavailable',
    hash: '#/settings/gateway',
    expect: [{ selector: '#gateway-settings-port-control', count: 1 }],
    opens: [
      { fill: '#gateway-settings-port-control', value: '23610', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-port-error' },
    ],
  },
  {
    name: 'settings-gateway-clash',
    // 55 NS4c.9, as 68 GQ.1 moves the section and GQ.9 gives its answer: the
    // gateway's line changed elsewhere: the clash line under the field with
    // Use this value, the section's alert, the value kept.
    set: 'session=admin&settings=ok&settingsput=conflict',
    hash: '#/settings/gateway',
    probe: 'clash-geometry',
    expect: [{ selector: '#gateway-settings-port-control', count: 1 }],
    opens: [
      { fill: '#gateway-settings-port-control', value: '23610', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-elsewhere' },
      { wait: `main p[role="alert"]:has-text("${S['save-rebased-clash'].slice(0, 20)}")` },
    ],
  },
  {
    name: 'settings-gateway-save-alert',
    // 55 NS4c.8, as 68 GQ.1 moves the section and GQ.10 gives its answer: the
    // manager did not answer the save: the section's alert.
    set: 'session=admin&settings=ok&settingsput=down',
    hash: '#/settings/gateway',
    expect: [{ selector: '#gateway-settings-port-control', count: 1 }],
    opens: [
      { fill: '#gateway-settings-port-control', value: '23610', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: `main p[role="alert"]:has-text("${S['api-client-unavailable'].slice(0, 20)}")` },
    ],
  },
  {
    name: 'settings-gateway-bind',
    // 66a BC.1 to BC.5, as 68 GQ.1 moves the section to the Gateway page: the
    // gateway's Bind choice with Only these, localhost and eno1 ticked: the
    // three rows with their address lines (the long interface name and its
    // long public IPv6 address among them: no sideways scroll at 320 px), the
    // reach line for the network, Save enabled.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    expect: [{ selector: '#gateway-settings-port-control', count: 1 }],
    opens: [
      { click: '#gateway-settings-box-1', then: '#gateway-settings-box-1:checked' },
      { wait: '#gateway-settings-box-0:checked' },
      { wait: '#gateway-settings-box-2:not(:checked)' },
      { wait: '#gateway-settings-save:not([aria-disabled])' },
      { wait: `#gateway-settings-reach:has-text("${S['bind-reach-network'].slice(0, 25)}")` },
      { wait: '#gateway-settings-line-1:has-text("192.168.50.210")' },
      { wait: '#gateway-settings-line-2:has-text("2001:db8:1234:5678:9abc:def0:1234:5678")' },
    ],
  },
  {
    name: 'settings-gateway-public-confirm',
    // 66a BC.8, as 68 GQ.1 moves the section: a choice with a public address
    // (the long interface): Save opens the confirm group naming it, the focus
    // on Cancel.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    probe: 'gateway-section-end',
    expect: [{ selector: '#gateway-settings-port-control', count: 1 }],
    opens: [
      { click: '#gateway-settings-box-2', then: '#gateway-settings-box-2:checked' },
      { click: '#gateway-settings-save', then: '#gateway-settings-confirm' },
      { wait: '#gateway-settings-confirm-public:has-text("2001:db8:1234:5678:9abc:def0:1234:5678")' },
      { wait: '#gateway-settings-confirm-cancel:focus' },
    ],
  },
  {
    name: 'settings-gateway-read-failed',
    // 66a 2.3, BC.11, as 68 GQ.1 moves the section: the interface list could
    // not be read: localhost with its fixed line, the failed text and Read
    // the interfaces again.
    set: 'session=admin&settings=ok&ifaces=down',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#gateway-settings-port-control', count: 1 },
      { selector: '#gateway-settings-box-0:checked', count: 1 },
      { selector: 'main', text: S['bind-read-failed'] },
      { selector: `main button:has-text("${S['bind-read-again']}")`, count: 1 },
    ],
  },
  {
    name: 'settings-gateway-all',
    // 66a decision 1, as 68 GQ.1 moves the section: All interfaces chosen:
    // the boxes stay listed, disabled.
    set: 'session=admin&settings=gwactive',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#gateway-settings-mode-all:checked', count: 1 },
      { selector: '#gateway-settings-box-0:disabled', count: 1 },
      { selector: '#gateway-settings-box-1:disabled', count: 1 },
      { selector: '#gateway-settings-box-2:disabled', count: 1 },
      { selector: '#gateway-settings-reach', text: S['bind-reach-network'] },
    ],
  },
  {
    name: 'settings-network-web-confirm',
    // 57 WA.2, WA.4, WA.12 (66b BW.2, BW.3): the web UI saved on localhost
    // moved to localhost and eno1 while the instances' range is dirty: the
    // confirm group in the control column with the network and the unsaved
    // Notices, the focus on Cancel. 68 GQ.11: the range is the section that
    // makes the page dirty now.
    set: 'session=admin&settings=webpinned',
    hash: '#/settings/network',
    probe: 'web-confirm-geometry',
    expect: [
      { selector: 'main fieldset', count: 3 },
      { selector: '#settings-web-mode-only:checked', count: 1 },
      { selector: '#settings-web-box-0:checked', count: 1 },
    ],
    opens: [
      { click: '#settings-range-box', then: '#settings-range-control:enabled' },
      { fill: '#settings-range-control', value: '23600-23650' },
      { click: '#settings-web-box-1', then: '#settings-web-save:not([aria-disabled])' },
      { click: '#settings-web-save', then: '#settings-web-confirm' },
      { wait: '#settings-web-confirm #settings-web-confirm-network' },
      { wait: '#settings-web-confirm #settings-web-confirm-unsaved' },
      { wait: '#settings-web-confirm-cancel:focus' },
    ],
  },
  {
    name: 'settings-network-web-public-confirm',
    // 66 section 8, 66b BW.3: the web UI saved on localhost, the long interface
    // (its public IPv6 address, its 31-character name) ticked: the confirm
    // group with the public Notice naming the address (the network Notice
    // gives way to it), the focus on Cancel; no sideways scroll at 320 px.
    set: 'session=admin&settings=webpinned',
    hash: '#/settings/network',
    expect: [
      { selector: 'main fieldset', count: 3 },
      { selector: '#settings-web-mode-only:checked', count: 1 },
    ],
    opens: [
      { click: '#settings-web-box-2', then: '#settings-web-save:not([aria-disabled])' },
      { click: '#settings-web-save', then: '#settings-web-confirm' },
      { wait: '#settings-web-confirm-public:has-text("2001:db8:1234:5678:9abc:def0:1234:5678")' },
      { gone: '#settings-web-confirm-network' },
      { wait: '#settings-web-confirm-cancel:focus' },
    ],
  },
  {
    name: 'settings-network-web-confirm-local',
    // 64 LO2b review (66b BW.3): the confirm with the local Notice shown (a
    // localhost-only target, the page not loopback), the web UI saved on All
    // and moved to Only localhost. Opened under pai.test (`host`): check
    // serves on 127.0.0.1, where the Notice is hidden. The icon must sit beside
    // the sentence, not above it, at both widths and in the text modes.
    set: 'session=admin&settings=ok',
    hash: '#/settings/network',
    host: true,
    probe: 'local-notice-geometry',
    textProbe: 'local-notice-text',
    expect: [
      { selector: 'main fieldset', count: 3 },
      { selector: '#settings-web-mode-all:checked', count: 1 },
    ],
    opens: [
      { click: '#settings-range-box', then: '#settings-range-control:enabled' },
      { fill: '#settings-range-control', value: '23600-23650' },
      { click: '#settings-web-mode-only', then: '#settings-web-mode-only:checked' },
      { click: '#settings-web-box-0', then: '#settings-web-box-0:checked' },
      { click: '#settings-web-save', then: '#settings-web-confirm' },
      { wait: '#settings-web-confirm #settings-web-confirm-local' },
      { wait: '#settings-web-confirm #settings-web-confirm-unsaved' },
      { wait: '#settings-web-confirm-cancel:focus' },
    ],
  },
  {
    name: 'settings-network-web-moved',
    // 57 WA.7, WA.8, WA.12: the 200 of the move: the app's panel alone, no
    // nav and no Menu button, the IPv6 url as the link, the heading focused;
    // a second later the 401s of the dying service have not landed on the
    // sign-in page.
    set: 'session=admin&settings=ok&settingsput=moved',
    hash: '#/settings/network',
    probe: 'moved-panel-geometry',
    expect: [{ selector: 'main fieldset', count: 3 }],
    opens: [
      { fill: '#settings-web-port-control', value: '23611', then: '#settings-web-save:not([aria-disabled])' },
      { click: '#settings-web-save', then: '#settings-web-confirm' },
      { click: '#settings-web-move', then: '#moved-heading:focus' },
      { gone: '#nav' },
      { gone: '#menu-button' },
      { wait: '#moved-link[href="http://[fd12:3456:789a:1::abcd]:23611/"]' },
      { sleep: 1000 },
      { gone: 'input[type="password"]' },
      { wait: '#moved-heading:focus' },
      // 64 LO.8: the command is four spans, one word each (pai, node, set,
      // web-listen); no fifth. The wbr after the address's colon is pinned by
      // CommandText.test.tsx (64 LO2b.1), not here: a wbr is no box to wait for.
      { wait: '#moved-command .command-word >> nth=3' },
      { gone: '#moved-command .command-word >> nth=4' },
    ],
  },
  {
    name: 'settings-network-web-moved-v6',
    // 64 LO2b: the move as settings-network-web-moved, from a web UI already on
    // an IPv6 address, so the command's address is the long one: at 320 px and
    // 200 % text it wraps at its colons and bracket with no sideways scroll,
    // and the four words stay whole.
    set: 'session=admin&settings=webv6&settingsput=moved',
    hash: '#/settings/network',
    probe: 'moved-panel-geometry',
    expect: [{ selector: 'main fieldset', count: 3 }],
    opens: [
      { fill: '#settings-web-port-control', value: '23611', then: '#settings-web-save:not([aria-disabled])' },
      { click: '#settings-web-save', then: '#settings-web-confirm' },
      { click: '#settings-web-move', then: '#moved-heading:focus' },
      { wait: '#moved-link[href="http://[fd12:3456:789a:1::abcd]:23611/"]' },
      { sleep: 1000 },
      { wait: '#moved-heading:focus' },
      { wait: '#moved-command .command-word >> nth=3' },
      { gone: '#moved-command .command-word >> nth=4' },
    ],
  },
  {
    name: 'settings-network-web-unchanged',
    // 57 WA.6 (66b BW.4): a 204: the group closes, the status says nothing
    // restarts, no panel. The web UI pinned on localhost by an explicit line;
    // the stub answers the 204 to any write and stores the choice sent.
    set: 'session=admin&settings=webpinned&settingsput=same',
    hash: '#/settings/network',
    expect: [{ selector: 'main fieldset', count: 3 }],
    opens: [
      { fill: '#settings-web-port-control', value: '23611', then: '#settings-web-save:not([aria-disabled])' },
      { click: '#settings-web-save', then: '#settings-web-confirm' },
      { click: '#settings-web-move', then: `fieldset:has(#settings-web-save) [role="status"]:has-text("${S['settings-web-bind-unchanged'].split('{0}')[0]}")` },
      { gone: '#settings-web-confirm' },
      { gone: '#moved' },
    ],
  },
  {
    name: 'settings-system',
    // 65 NS6c.2: the System page as loaded on every OS but Windows: the field
    // with the Default box ticked and the input disabled at the default, the
    // always-visible note, and Save aria-disabled while the section is clean.
    set: 'session=admin&settings=ok',
    hash: '#/settings/system',
    expect: [
      { selector: '#page-heading', text: S['settings-system-title'] },
      { selector: 'main h2', count: 2 },
      { selector: 'main fieldset', count: 1 },
      { selector: 'main dl.assets', absent: true },
      { selector: '#settings-models-dir-box:checked' },
      { selector: '#settings-models-dir-control:disabled' },
      { selector: '#settings-models-dir-save[aria-disabled="true"]' },
      { selector: '#settings-models-dir-note', count: 1 },
      { selector: '#settings-models-dir-outside a', text: 'Qwen3-27B' },
    ],
  },
  {
    // Brief 129 LW129.7: the Logs section, after the models folder.
    name: 'settings-system-logs',
    set: 'session=admin&settings=ok',
    hash: '#/settings/system',
    expect: [
      { selector: 'main h2', text: S['settings-logs-title'] },
      { selector: 'main a[href="#/logs/manager"]', text: S['settings-logs-manager'] },
      { selector: 'main a[href="#/logs/web"]', text: S['settings-logs-web'] },
      { selector: 'main a[href="#/logs/web"] .visually-hidden', text: S['logs-opens-window'] },
    ],
  },
  {
    // Brief 133 133.1, 133.11: the session timeout as loaded: the box
    // ticked, the input disabled at the default with its unit.
    name: 'settings-system-session',
    set: 'session=admin&settings=ok',
    hash: '#/settings/system',
    expect: [
      { selector: 'main h2', text: S['settings-session-title'] || '133: no title' },
      { selector: '#settings-session-box:checked' },
      { selector: '#settings-session-control:disabled' },
      { selector: '#settings-session-unit', text: 'min' },
      { selector: '#settings-session-save[aria-disabled="true"]' },
    ],
  },
  {
    // 133.8, 133.11: above 60, the Notice on its own line of the field.
    name: 'settings-system-session-long',
    set: 'session=admin&settings=ok',
    hash: '#/settings/system',
    probe: 'notice-spacing',
    expect: [{ selector: '#settings-session-box' }],
    opens: [
      { click: '#settings-session-box', then: '#settings-session-control:enabled' },
      { fill: '#settings-session-control', value: '480', then: 'fieldset:has(#settings-session-control) .notice svg.icon' },
    ],
  },
  {
    // 133.3: the page's check: the error under the field, the focus back.
    name: 'settings-system-session-check',
    set: 'session=admin&settings=ok',
    hash: '#/settings/system',
    expect: [{ selector: '#settings-session-box' }],
    opens: [
      { click: '#settings-session-box', then: '#settings-session-control:enabled' },
      { fill: '#settings-session-control', value: '5', then: '#settings-session-save:not([aria-disabled])' },
      { click: '#settings-session-save', then: '#settings-session-error' },
      { wait: '#settings-session-control:focus' },
    ],
  },
  {
    // 133.6: the line changed elsewhere: the clash line and the alert.
    name: 'settings-system-session-clash',
    set: 'session=admin&settings=ok&settingsput=conflict',
    hash: '#/settings/system',
    expect: [{ selector: '#settings-session-box' }],
    opens: [
      { click: '#settings-session-box', then: '#settings-session-control:enabled' },
      { fill: '#settings-session-control', value: '45', then: '#settings-session-save:not([aria-disabled])' },
      { click: '#settings-session-save', then: '#settings-session-elsewhere' },
      { wait: `fieldset:has(#settings-session-save) [role="alert"]:has-text("${S['settings-rebased'].slice(0, 20)}")` },
    ],
  },
  {
    // 133.7: a refused line in bff.ini: the Notice inside the field.
    name: 'settings-system-session-refused',
    set: 'session=admin&settings=sessionrefused',
    hash: '#/settings/system',
    probe: 'notice-spacing',
    expect: [
      { selector: 'fieldset:has(#settings-session-control) .notice svg.icon', count: 1 },
      { selector: '#settings-session-control:enabled[value="5"]', count: 1 },
    ],
  },
  {
    // 133.13, .15, .27, .28: the switching figures at their defaults.
    name: 'settings-gateway-switching',
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    probe: ['gateway-switching', 'gateway-section-end'],
    expect: [
      { selector: 'main h3', text: S['settings-gateway-switch-title'] || '133: no title' },
      { selector: '#gateway-settings-switch-more:not([open])', count: 1 },
      { selector: '#gateway-settings-switch-more summary', text: S['settings-gateway-switch-more'] || '133: no summary' },
      { selector: '#gateway-settings-switch-stay-control:disabled[value="2"]', count: 1 },
      { selector: '#gateway-settings-switch-held-box:checked', count: 1 },
    ],
  },
  {
    // 133.15, .18, .25: a 90 s line, a short wait and a folded line.
    name: 'settings-gateway-switching-set',
    set: 'session=admin&settings=ok&gwrow=switch',
    hash: '#/settings/gateway',
    probe: ['gateway-switching', 'notice-spacing'],
    expect: [
      { selector: '#gateway-settings-switch-more[open]', count: 1 },
      { selector: '#gateway-settings-switch-stay-control:enabled[value="2"]', count: 1 },
      { selector: 'main', text: (S['settings-gateway-affinity-ttl-exact'] || '').replace('{0}', '90') },
      { selector: 'main .notice', text: (S['settings-gateway-switch-short-wait'] || '133: no notice').replace('{0}', S['settings-gateway-switch-stay']) },
    ],
  },
  {
    // 133.21, .22: a running gateway, switching figures alone.
    name: 'settings-gateway-switching-live',
    set: 'session=admin&settings=gwactive&gqput=ok',
    hash: '#/settings/gateway',
    probe: 'gateway-switching',
    expect: [{ selector: '#gateway-settings-switch-stay-box', count: 1 }],
    opens: [
      { click: '#gateway-settings-switch-stay-box', then: '#gateway-settings-switch-stay-control:enabled' },
      { fill: '#gateway-settings-switch-stay-control', value: '5', then: `#gateway-settings-restart-note:has-text("${S['settings-gateway-switch-save-note'] || '133: no note'}")` },
      { wait: `#gateway-settings-save:has-text("${S['settings-gateway-settings-save']}")` },
      { click: '#gateway-settings-save', then: `main p[role="status"]:has-text("${S['settings-gateway-switch-saved'] || '133: no status'}")` },
    ],
  },
  {
    // 133.16, .19: a bad figure in the closed fold: Save opens it.
    name: 'settings-gateway-switching-check',
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    probe: 'gateway-switching',
    expect: [{ selector: '#gateway-settings-switch-more', count: 1 }],
    opens: [
      { click: '#gateway-settings-switch-more summary', then: '#gateway-settings-switch-start-box' },
      { click: '#gateway-settings-switch-start-box', then: '#gateway-settings-switch-start-control:enabled' },
      { fill: '#gateway-settings-switch-start-control', value: '59', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-switch-more summary', then: '#gateway-settings-switch-more:not([open])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-switch-start-error' },
      { wait: '#gateway-settings-switch-more[open]' },
      { wait: '#gateway-settings-switch-start-control:focus' },
    ],
  },
  {
    // 133.23: the server's refusal, in seconds under a minutes field.
    name: 'settings-gateway-switching-refused',
    set: 'session=admin&settings=ok&gqput=switch',
    hash: '#/settings/gateway',
    probe: 'gateway-switching',
    expect: [{ selector: '#gateway-settings-switch-stay-box', count: 1 }],
    opens: [
      { click: '#gateway-settings-switch-stay-box', then: '#gateway-settings-switch-stay-control:enabled' },
      { fill: '#gateway-settings-switch-stay-control', value: '5', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-switch-stay-error' },
      { wait: '#gateway-settings-switch-stay-control:focus' },
    ],
  },
  {
    // Brief 129 LW129.6: the gateway log's link in the Switch row.
    name: 'settings-gateway-log',
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    expect: [
      { selector: '.gateway-switch a[href="#/logs/gateway"]', text: S['instance-show-log'] },
      { selector: 'a[href="#/logs/gateway"] .visually-hidden', text: S['logs-opens-window'] },
    ],
  },
  {
    name: 'settings-system-refused',
    // 65 NS6c.5: a refused folder: the field with the input enabled holding the
    // file's value and the Notice with its icon inside the field, after the
    // field's notes (NS3b.10's 12 px gap no longer applies: the notice sits in
    // the field's grid, and notice-spacing measures its row gap there).
    set: 'session=admin&settings=modelsdir',
    hash: '#/settings/system',
    probe: 'notice-spacing',
    expect: [
      { selector: '#page-heading', text: S['settings-system-title'] },
      { selector: 'main fieldset', count: 1 },
      { selector: 'main dl.assets', absent: true },
      { selector: 'main fieldset .notice', count: 1 },
      { selector: 'main .notice svg.icon', count: 1 },
      { selector: '#settings-models-dir-control:enabled' },
      { selector: '#settings-models-dir-control[value="models"]', count: 1 },
    ],
  },
  {
    name: 'settings-system-saved',
    // 65 NS6c.4: the saved models folder: the status says new downloads go to
    // the fresh folder, that nothing restarted and where the old folder's files go.
    // 65 NS6d.3: the short path in that sentence stays whole (path-whole).
    set: 'session=admin&settings=ok&settingsput=ok',
    hash: '#/settings/system',
    probe: 'path-whole',
    expect: [{ selector: 'main fieldset', count: 1 }],
    opens: [
      { click: '#settings-models-dir-box', then: '#settings-models-dir-control:enabled' },
      { fill: '#settings-models-dir-control', value: '/srv/models', then: '#settings-models-dir-save:not([aria-disabled])' },
      { click: '#settings-models-dir-save', then: `fieldset:has(#settings-models-dir-save) [role="status"]:has-text("${S['settings-models-dir-saved'].split('{0}')[0]}")` },
    ],
  },
  {
    name: 'settings-system-no-access',
    // 65 NS6c.5: the folder the instance account cannot list and write: the
    // refusal under the field, the focus on the input, a path of no space
    // wrapping inside the control column at 320 px. 65 NS6d.3: the refused
    set: 'session=admin&settings=ok&settingsput=dirnoaccess',
    hash: '#/settings/system',
    expect: [{ selector: 'main fieldset', count: 1 }],
    opens: [
      { click: '#settings-models-dir-box', then: '#settings-models-dir-control:enabled' },
      { fill: '#settings-models-dir-control', value: '/mnt/shared-storage/llama-models/quantized-gguf-collection-2026-12', then: '#settings-models-dir-save:not([aria-disabled])' },
      { click: '#settings-models-dir-save', then: '#settings-models-dir-error' },
      { wait: '#settings-models-dir-control:focus' },
    ],
  },
  {
    name: 'settings-system-busy',
    // 65 NS6c.6: a download is running: the section's alert says the folder
    // cannot change until it ends, the value kept, and no field is marked.
    set: 'session=admin&settings=ok&settingsput=dirbusy',
    hash: '#/settings/system',
    expect: [{ selector: 'main fieldset', count: 1 }],
    opens: [
      { click: '#settings-models-dir-box', then: '#settings-models-dir-control:enabled' },
      { fill: '#settings-models-dir-control', value: '/srv/models', then: '#settings-models-dir-save:not([aria-disabled])' },
      { click: '#settings-models-dir-save', then: `fieldset:has(#settings-models-dir-save) [role="alert"]:has-text("${S['api-node-models-dir-busy'].slice(0, 20)}")` },
      { gone: '#settings-models-dir-error' },
      { wait: 'fieldset [role="alert"] a[href="#/profiles/model"]' },
    ],
  },
  {
    name: 'settings-system-clash',
    // 65 NS6c.7: the folder changed elsewhere: the clash line under the field
    // with Use this value, the section's alert, the value kept.
    set: 'session=admin&settings=ok&settingsput=conflict',
    hash: '#/settings/system',
    probe: 'clash-geometry',
    expect: [{ selector: 'main fieldset', count: 1 }],
    opens: [
      { click: '#settings-models-dir-box', then: '#settings-models-dir-control:enabled' },
      { fill: '#settings-models-dir-control', value: '/srv/models', then: '#settings-models-dir-save:not([aria-disabled])' },
      { click: '#settings-models-dir-save', then: '#settings-models-dir-elsewhere' },
      { wait: `fieldset:has(#settings-models-dir-save) [role="alert"]:has-text("${S['settings-rebased'].slice(0, 20)}")` },
    ],
  },
  {
    name: 'settings-system-windows',
    // 125 MW125.3: Windows as loaded: the same section as elsewhere with the
    // Windows intro and note, and no command before a refusal.
    set: 'session=admin&settings=windows',
    hash: '#/settings/system',
    expect: [
      { selector: '#page-heading', text: S['settings-system-title'] },
      { selector: 'main fieldset', count: 1 },
      { selector: 'main dl.assets', absent: true },
      { selector: '#settings-models-dir-box:checked' },
      { selector: '#settings-models-dir-control:disabled' },
      { selector: `main p.intro:has-text("${(S['settings-models-dir-intro-windows'] || 'MW125: no Windows intro').slice(0, 60)}")`, count: 1 },
      { selector: `#settings-models-dir-note:has-text("${(S['settings-models-dir-note-windows'] || 'MW125: no Windows note').slice(0, 60)}")`, count: 1 },
      { selector: '#settings-models-dir-grant', absent: true },
    ],
  },
  {
    name: 'settings-system-windows-saved',
    // 125 MW125.4: the saved folder on Windows.
    set: 'session=admin&settings=windows&settingsput=ok',
    hash: '#/settings/system',
    expect: [{ selector: 'main fieldset', count: 1 }],
    opens: [
      { click: '#settings-models-dir-box', then: '#settings-models-dir-control:enabled' },
      { fill: '#settings-models-dir-control', value: 'D:\\models', then: '#settings-models-dir-save:not([aria-disabled])' },
      { click: '#settings-models-dir-save', then: `fieldset:has(#settings-models-dir-save) [role="status"]:has-text("${(S['settings-models-dir-saved-windows'] || 'MW125: no saved text').split('{0}')[0]}")` },
    ],
  },
  {
    name: 'settings-system-windows-link',
    // 125 MW125.5: the link refusal, both paths, the long real one wrapping.
    set: 'session=admin&settings=windows&settingsput=dirlink',
    hash: '#/settings/system',
    expect: [{ selector: 'main fieldset', count: 1 }],
    opens: [
      { click: '#settings-models-dir-box', then: '#settings-models-dir-control:enabled' },
      { fill: '#settings-models-dir-control', value: 'D:\\link', then: '#settings-models-dir-save:not([aria-disabled])' },
      { click: '#settings-models-dir-save', then: '#settings-models-dir-error' },
      { wait: '#settings-models-dir-control:focus' },
      { wait: '#settings-models-dir-error:has-text("quantized-gguf-collection-2026-12")' },
    ],
  },
  {
    name: 'settings-system-windows-no-read',
    // 125 MW125.6 to .10: the refusal with its command, a press on Copy (the
    // clipboard differs per browser: either outcome), and the row's geometry.
    set: 'session=admin&settings=windows&settingsput=dirnoread',
    hash: '#/settings/system',
    probe: 'grant-command',
    expect: [{ selector: 'main fieldset', count: 1 }],
    opens: [
      { click: '#settings-models-dir-box', then: '#settings-models-dir-control:enabled' },
      { fill: '#settings-models-dir-control', value: 'D:\\shared-storage\\llama-models\\quantized-gguf-collection-2026-12', then: '#settings-models-dir-save:not([aria-disabled])' },
      { click: '#settings-models-dir-save', then: '#settings-models-dir-grant' },
      { click: 'fieldset button.ot-add', then: '#settings-models-dir-grant-status:not(:empty)' },
    ],
  },
  {
    name: 'settings-system-failed',
    // 36 NS3b.3: the manager did not answer 500: the failure and Read again.
    set: 'session=admin&settings=failed',
    hash: '#/settings/system',
    expect: [
      { selector: '#page-heading', text: S['settings-system-title'] },
      { selector: 'main p', text: S['settings-failed'] },
      { selector: `main button:has-text("${S['read-again']}")`, count: 1 },
    ],
  },
  {
    name: 'loading-settings-system',
    // 36 NS3b.3: the read held: the h1, the hidden status and three lines.
    set: 'session=admin&settings=ok&load=slow',
    hash: '#/settings/system',
    hold: true,
    expect: [
      { selector: '#page-heading', text: S['settings-system-title'] },
      { selector: 'main .skeleton', count: 3 },
      { selector: '[role="status"]' },
      { selector: '.visually-hidden' },
    ],
  },
  {
    name: 'settings-gateway',
    // 58 GS.1, GS.2, GS.9: the gateway off and stopped: the Switch unchecked
    // with Off and Stopped beside it, two facts (Source and the client base
    // URL with Copy: 60 CU.1); 68 GQ.1: the Address row and its link are
    // gone, the Address and limits section sits under the list. Brief 61
    // GK.1, GK.3: the API keys card last, in place of the keys line, its
    // table of two keys.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    probe: ['gateway-switch-row', 'gateway-url-port'],
    opens: [
      { wait: 'table.gateway-keys tbody tr >> nth=1' },
      { wait: '#gateway-keys-new' },
    ],
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: '#settings-gateway-switch:not(:checked)', count: 1 },
      { selector: '#settings-gateway-word', text: S['instances-boot-off'] },
      { selector: '#settings-gateway-state', text: S['instance-state-inactive'] },
      { selector: '#settings-gateway-hint', text: S['settings-gateway-hint'] },
      { selector: 'main dl.assets', count: 1 },
      { selector: 'main dt', count: 2 },
      { selector: '#gateway-settings-reach', text: S['instance-address-local'] },
      { selector: '#settings-gateway-client-url', text: 'http://127.0.0.1:23600/v1' },
      { selector: '#settings-gateway-client-url-copy', count: 1 },
      { selector: '#settings-gateway-note', absent: true },
      { selector: '#gateway-routes', absent: true },
      { selector: 'main h2', text: S['gateway-keys-title'], count: 1 },
      { selector: '#gateway-keys table.gateway-keys tbody tr', count: 2 },
      { selector: '#gateway-keys tbody td', text: 'ID 3f2a9c01' },
      { selector: 'main p.intro code', absent: true },
    ],
  },
  {
    name: 'settings-gateway-keys-table',
    // 61 GK.3, GK.14 (the GK2a review's amendment): the table at both widths,
    // its columns, the created line, the box (probe).
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    probe: ['gateway-keys-table', 'gateway-section-end'],
    opens: [{ wait: 'table.gateway-keys tbody tr >> nth=1' }],
    expect: [{ selector: '#gateway-keys-title', count: 1 }],
  },
  {
    name: 'settings-gateway-unreadable',
    // 124 GS124.7b: a gateway.ini the manager cannot read: the Notice in the place of Address and limits, the rest of the page as it is.
    set: 'session=admin&settings=gwunreadable&gwkeys=empty&gwroutes=two',
    hash: '#/settings/gateway',
    opens: [{ wait: '#settings-gateway-file-unreadable' }],
    expect: [
      { selector: '#settings-gateway-file-unreadable', text: S['settings-gateway-file-unreadable'].replace('{0}', 'gateway.ini') },
      { selector: '#settings-gateway-switch', count: 1 },
      { selector: '#gateway-routes', absent: true },
      { selector: '#gateway-settings-save', absent: true },
      { selector: '#settings-gateway-client-url', absent: true },
    ],
  },
  {
    name: 'traffic',
    // 111 GS111.1, GS111.4 to GS111.7: two models, both Available, one instance each.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=two',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes li.gateway-leaf' }],
    expect: [
      // 111b GS111.12: the live line, the Switch checked at the first arrival, the time of the answer.
      { selector: '#gateway-routes-live:checked', count: 1 },
      { selector: '.traffic-bar .gateway-routes-live time[datetime]', count: 1 },
      { selector: 'main h1', text: S['gateway-routes-title'], count: 1 },
      // 132 LT132.2 to .7: the tree, one row per model and path it answers.
      { selector: '#gateway-routes .gateway-tree > .gateway-path', count: 6 },
      { selector: '#gateway-routes .gateway-tree h2 code', text: '/chat/completions', count: 1 },
      { selector: '#gateway-routes li.gateway-leaf', count: 4 },
      { selector: '#gateway-routes li.gateway-leaf .gateway-leaf-state', text: S['instance-state-active'], count: 4 },
      { selector: '#gateway-routes .gateway-leaf-who .mono', text: 'strata@0f902a3d', count: 3 },
      { selector: '#gateway-routes a[href="#/instances/39740683"]', count: 1 },
      { selector: '#gateway-routes .gateway-tree li', text: S['gateway-traffic-self'], count: 1 },
      { selector: '#gateway-routes .gateway-tree li', text: S['gateway-traffic-none'], count: 1 },
      { selector: '#gateway-speeds', absent: true },
      { selector: 'main a[href="#/speeds"]', absent: true },
      { selector: '#gateway-routes .gateway-routes-reason', absent: true },
    ],
  },
  {
    name: 'traffic-down',
    // 111 GS111.2, GS111.6: Swift's instance failed: Not available, Failed, no reason line.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=down',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes li.gateway-leaf' }],
    expect: [
      { selector: '#gateway-routes .gateway-leaf-state', text: S['instance-state-failed'], count: 3 },
      { selector: '#gateway-routes .gateway-routes-reason', absent: true },
    ],
  },
  {
    name: 'traffic-multi',
    // 111 GS111.7, GS111.8: two instances on the embedder (the spare labelled and stopped), Swift running but not listed (the rename case), a third model.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=multi',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes li.gateway-leaf' }],
    expect: [
      // 132 LT132.4: one model on two instances is two rows.
      { selector: '#gateway-routes a[href="#/instances/5b1e09aa"]', text: 'Embedder spare', count: 1 },
      { selector: '#gateway-routes a[href="#/instances/39740683"]', count: 1 },
      { selector: '#gateway-routes .gateway-routes-reason', text: S['gateway-routes-not-listed'] },
    ],
  },
  // Brief 127 (GW10.23, slice GW10c): a startable model, a blocked one and a
  // switch in each phase, the names from the instance list (`turns=`).
  ...[
    ['traffic-on-request', 'set', 'onrequest', '', null],
    ['traffic-blocked', 'blocked', 'blocked', '', S['gateway-routes-blocked']],
    ['traffic-wait', 'wait', 'wait', '', S['switching-waits']],
    ['traffic-stop', 'stop', 'stop', '', S['switching-stops']],
    ['traffic-start', 'start', 'start', '', S['switching-starting']],
    ['traffic-wait-long', 'wait', 'wait', '&unfitname=long', S['switching-when-idle']],
  ].map(([name, turns, routes, extra, reason]) => ({
    name,
    set: `session=admin&settings=gwactive&gwkeys=empty&turns=${turns}&gwroutes=${routes}${extra}`,
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes li.gateway-leaf' }],
    expect: [
      { selector: '#gateway-routes-on-request-hint', text: S['gateway-routes-on-request-hint'] },
      reason === null
        ? { selector: '#gateway-routes .gateway-leaf-state', text: S['gateway-routes-on-request'] }
        : { selector: '#gateway-routes .gateway-routes-reason', text: reason.split('{0}')[0] },
    ],
  })),
  {
    name: 'traffic-empty',
    // 111 GS111.9: a path with no model: the sentence and the link to the instance profiles.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=empty',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes .gateway-routes-empty' }],
    expect: [
      // 111b GS111.13b: the empty path's Message is a class, not the one id of the page.
      { selector: '#gateway-routes .gateway-routes-empty', text: S['gateway-routes-empty'] },
      { selector: '#gateway-routes #gateway-routes-message', count: 1 },
      { selector: '#gateway-routes a[href="#/profiles/instance"]', text: S['gateway-routes-empty-link'], count: 1 },
      { selector: '#gateway-routes .gateway-board', absent: true },
    ],
  },
  {
    name: 'traffic-flip',
    // 111b GS111.13, GS111.19: the reads answer two models Available, then, set
    // by the page itself once its tree is drawn (as `traffic-stale`), Swift down: the status region says it, the model's word turns,
    // the Switch stays checked. The clock (Playwright's) moves 5 s per poll.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=two',
    hash: '#/traffic',
    clock: true,
    probe: 'gateway-tree',
    opens: [
      { wait: '#gateway-routes li.gateway-leaf >> nth=3', timeout: 15000 },
      { script: () => fetch('/__set?gwroutes=down').then((r) => r.status) },
      {
        forward: 5000,
        response: '/api/gateway/routes',
        until: '#gateway-routes-status:has-text("Swift-Qwen4-35B-A3B-Q8_K_XL")',
        max: 6,
      },
      { wait: `#gateway-routes-status[role="status"]:has-text("${S['gateway-routes-now-unavailable'].replace('{0}', 'Swift-Qwen4-35B-A3B-Q8_K_XL')}")` },
      { wait: '#gateway-routes li.gateway-leaf .gateway-leaf-state:has-text("' + S['instance-state-failed'] + '") >> nth=0' },
    ],
    expect: [
      { selector: '#gateway-routes li.gateway-leaf', count: 4 },
      { selector: '#gateway-routes-live:checked', count: 1 },
    ],
  },
  {
    name: 'traffic-stale',
    // 111b GS111.18, 134 LT134.8: the reads fail once the tree is on screen:
    // from the one 15 s after the last good answer the strip says so, the tree
    // kept. `stale=on` is set by the page itself, after its first good read: a
    // page an earlier state left open polls the same stub, and would take the
    // one good answer a `stale=on` set before the load leaves.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=two',
    hash: '#/traffic',
    clock: true,
    probe: 'gateway-tree',
    opens: [
      { wait: '#gateway-routes li.gateway-leaf >> nth=3', timeout: 15000 },
      { script: () => fetch('/__set?stale=on').then((r) => r.status) },
      {
        forward: 5000,
        response: '/api/gateway/routes',
        until: `.logs-strip #gateway-traffic-note:has-text("${S['stale-state'].split('{0}')[0]}")`,
        max: 8,
      },
      { wait: '.logs-strip #gateway-traffic-note time[datetime]' },
    ],
    // `expect` is read before `opens`: only what the first paint holds.
    expect: [
      { selector: 'main h1', text: S['gateway-routes-title'] },
      { selector: '#gateway-routes-message', absent: true },
    ],
  },
  {
    name: 'traffic-unreachable',
    // 111 GS111.10: 503 gateway-unreachable: one sentence, no list, no button.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=unreachable',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes-message' }],
    expect: [
      { selector: '#gateway-routes-message', text: S['api-gateway-unreachable'] },
      { selector: '#gateway-routes .gateway-board', absent: true },
      { selector: '#gateway-routes button', absent: true },
    ],
  },
  {
    name: 'traffic-long',
    // 111 GS111.11: a 64-character model name and a 48-character label wrap inside the box.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=long',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes li.gateway-leaf' }],
    expect: [
      { selector: '#gateway-routes li.gateway-leaf', count: 3 },
      { selector: '#gateway-routes a[href="#/instances/0f902a3d"]', count: 3 },
    ],
  },
  {
    name: 'traffic-many',
    // 132 section 7: 20 text models, 60 rows, no sideways scroll.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=many',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [
      { wait: '#gateway-routes li.gateway-leaf >> nth=59' },
      // 134 section 5: the bar stays in sight with the box at its end (probe).
      { script: () => { const box = document.getElementById('gateway-routes'); box.scrollTop = box.scrollHeight } },
    ],
    expect: [{ selector: '#gateway-routes li.gateway-leaf', count: 60 }],
  },
  {
    name: 'traffic-unknown',
    // 132 LT132.5: an older gateway says no paths: every model under Paths not known.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=old&traffic=old',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [
      { wait: '#gateway-routes li.gateway-leaf' },
      // 132 LT132.16: the older gateway's sentence.
      { wait: `#gateway-traffic-note:has-text("${S['api-gateway-traffic-unsupported']}")` },
    ],
    expect: [
      { selector: '#gateway-routes .gateway-path h2', text: S['gateway-traffic-unknown-paths'], count: 1 },
      { selector: '#gateway-routes p.muted', text: S['gateway-traffic-unknown-paths-hint'], count: 1 },
      { selector: '#gateway-routes li.gateway-leaf', count: 2 },
      { selector: '#gateway-routes .gateway-serving', absent: true },
      // Design review A2: no legend and no speed note against an older gateway.
      { selector: '#gateway-routes .gateway-legend', absent: true },
      { selector: '#gateway-routes p:has-text("Tokens per second are")', absent: true },
    ],
  },
  {
    name: 'traffic-mix',
    // 132 LT132.17 to .22: in, out, working, waiting and both live speeds at once.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=two&traffic=mix',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [
      { wait: '#gateway-routes .gateway-chips >> nth=0' },
      { wait: `#gateway-routes .gateway-leaf-speed:has-text("${fillS('gateway-traffic-speed-answering', '41.7')}") >> nth=0` },
      // 132 section 7: the Animation switch Off for the picture: a moving wave
      // would make two runs differ.
      { click: '#gateway-traffic-animation', then: '#gateway-traffic-animation:not(:checked)' },
      { wait: '#gateway-routes .gateway-board[data-motion="off"]' },
    ],
    expect: [
      { selector: '#gateway-routes ul.gateway-legend li', count: 4 },
      { selector: '#gateway-routes .gateway-board .gateway-serving', count: 7 },
      // 132 LT132.25, .28: with Animation Off the waves stand still (the
      // board's off marker is awaited after the click, above).
      { selector: '#gateway-routes path.gateway-wave[data-direction="in"][d^="M"]', count: 1 },
      { selector: '#gateway-routes path.gateway-wave[data-direction="out"][d^="M"]', count: 1 },
    ],
  },
  {
    name: 'traffic-reduced',
    // 132 LT132.27, .28: the system asks for reduced motion: the Switch is Off
    // at arrival, the waves stand.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=two&traffic=mix',
    hash: '#/traffic',
    reducedMotion: true,
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes .gateway-chips >> nth=0' }],
    expect: [
      { selector: '#gateway-traffic-animation:not(:checked)', count: 1 },
      { selector: '.traffic-bar label.check', text: S['gateway-traffic-animation'] + S['node-usage-live-off'], count: 1 },
      { selector: '#gateway-routes .gateway-board[data-motion="off"]', count: 1 },
      { selector: '#gateway-routes path.gateway-wave[data-direction="in"][d^="M"]', count: 1 },
      { selector: '#gateway-routes path.gateway-wave[data-direction="out"][d^="M"]', count: 1 },
    ],
  },
  {
    name: 'traffic-held',
    // 132 section 1: one held on its row, one on the path's node (two stopped instances).
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=twostopped&traffic=wait',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes li.gateway-leaf[data-state="waiting"]' }],
    expect: [
      { selector: '#gateway-routes li.gateway-leaf[data-state="waiting"]', count: 1 },
      { selector: '#gateway-routes .gateway-path > .gateway-node .gateway-chips', count: 1 },
    ],
  },
  {
    name: 'traffic-last',
    // 132 LT132.20: nothing served, the last answer's speed.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=two&traffic=last',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: `#gateway-routes .gateway-leaf-speed:has-text("${fillS('gateway-traffic-speed-last', '812', '44.0')}") >> nth=0` }],
    expect: [{ selector: '#gateway-routes .gateway-chips > span', absent: true }],
  },
  ...[
    ['traffic-lost', 'lost', S['gateway-traffic-lost']],
    ['traffic-full', 'full', S['api-gateway-traffic-full']],
  ].map(([name, traffic, sentence]) => ({
    name,
    // 132 LT132.16: the sentence, no number.
    set: `session=admin&settings=gwactive&gwkeys=empty&gwroutes=two&traffic=${traffic}`,
    hash: '#/traffic',
    probe: name === 'traffic-lost' ? ['gateway-tree', 'strip-icon-row'] : 'gateway-tree',
    opens: [{ wait: `#gateway-traffic-note:has-text("${sentence}")` }],
    expect: [{ selector: '#gateway-routes .gateway-serving', absent: true }],
  })),
  // Brief 135 section 7: folded branches. `script` presses, as a click would.
  ...[
    ['traffic-folded', 'gwroutes=two&traffic=mix', '#gateway-traffic-fold', [
      { selector: '#gateway-routes li.gateway-leaf', absent: true },
      { selector: '#gateway-traffic-fold', text: S['cards-expand-all'] },
      { selector: '#gateway-routes .gateway-fold-states >> nth=0', count: 1 },
      { selector: '#gateway-routes .gateway-path .gateway-serving >> nth=0', count: 1 },
      { selector: '#gateway-routes .gateway-path .gateway-chips >> nth=0', count: 1 },
      { selector: '#gateway-routes path.gateway-wave[data-direction="in"][d^="M"] >> nth=0', count: 1 },
      { selector: '#gateway-routes path.gateway-wave[data-direction="out"][d^="M"] >> nth=0', count: 1 },
    ]],
    ['traffic-folded-one', 'gwroutes=two&traffic=mix', '#gateway-routes h2 button:has-text("/chat/completions")', [
      { selector: '#gateway-routes h2 button[aria-expanded="false"]', count: 1 },
      { selector: '#gateway-routes li.gateway-leaf >> nth=0', count: 1 },
      { selector: '#gateway-traffic-fold', text: S['cards-collapse-all'] },
    ]],
    ['traffic-folded-down', 'gwroutes=down', '#gateway-traffic-fold', [
      { selector: '#gateway-routes .gateway-fold-states >> nth=0', text: fillS('gateway-traffic-fold-state', '1', S['instance-state-failed']) },
    ]],
    ['traffic-folded-notes', 'turns=wait&gwroutes=wait', '#gateway-traffic-fold', [
      { selector: '#gateway-routes .gateway-path span.muted >> nth=0', text: fillS('gateway-traffic-fold-notes', '2') },
    ]],
    ['traffic-folded-many', 'gwroutes=many', '#gateway-traffic-fold', [
      { selector: '#gateway-routes .gateway-fold-states >> nth=0', text: fillS('gateway-traffic-fold-state', '20', S['instance-state-active']) },
    ]],
    ['traffic-folded-unknown', 'gwroutes=old&traffic=old', '#gateway-traffic-fold', [
      { selector: '#gateway-routes p.muted', text: S['gateway-traffic-unknown-paths-hint'], count: 1 },
      { selector: '#gateway-routes .gateway-fold-states', count: 1 },
      { selector: '#gateway-routes .gateway-serving', absent: true },
    ]],
  ].map(([name, extra, press, expect]) => ({
    name,
    set: `session=admin&settings=gwactive&gwkeys=empty&${extra}`,
    hash: '#/traffic',
    probe: ['gateway-tree', 'gateway-fold-states', 'gateway-fold-ring'],
    opens: [
      { wait: '#gateway-routes li.gateway-leaf >> nth=0' },
      { click: '#gateway-traffic-animation', then: '#gateway-traffic-animation:not(:checked)' },
      { click: press, then: '#gateway-routes h2 button[aria-expanded="false"] >> nth=0' },
      // `expect` is read before `opens`: what the press makes is waited for here.
      ...expect.map((want) =>
        want.absent
          ? { gone: want.selector }
          : { wait: want.text === undefined ? want.selector : `${want.selector.replace(/ >> nth=0$/, '')}:has-text("${want.text}") >> nth=0` },
      ),
    ],
    expect: [],
  })),
  // Design review of brief 134 (LT134.25): a 27-character label; the chat row
  // has a count, the same instance's other rows are idle.
  ...['count-read', 'count-write', 'count-both'].map((traffic) => ({
    name: `traffic-label-${traffic}`,
    set: `session=admin&settings=gwactive&gwkeys=empty&gwroutes=label27&traffic=${traffic}`,
    hash: '#/traffic',
    probe: ['gateway-tree', 'gateway-rows-960'],
    opens: [
      { wait: '#gateway-routes .gateway-leaf-speed strong >> nth=0' },
      { click: '#gateway-traffic-animation', then: '#gateway-traffic-animation:not(:checked)' },
    ],
    expect: [],
  })),
  // Brief 134 LT134.27: the engine's own counts.
  ...[
    ['traffic-count-read', 'count-read', fillS('gateway-traffic-count-reading-of', '12,400', '43,000')],
    ['traffic-count-write', 'count-write', fillS('gateway-traffic-count-answering', '1,204')],
    ['traffic-count-both', 'count-both', fillS('gateway-traffic-count-reading-of-short', '163,840', '163,840')],
  ].map(([name, traffic, words]) => ({
    name,
    set: `session=admin&settings=gwactive&gwkeys=empty&gwroutes=two&traffic=${traffic}`,
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [
      { wait: `#gateway-routes .gateway-leaf-speed:has-text("${words}") >> nth=0` },
      { click: '#gateway-traffic-animation', then: '#gateway-traffic-animation:not(:checked)' },
    ],
    expect: [{ selector: '#gateway-routes li.gateway-leaf', count: 4 }],
  })),
  {
    name: 'traffic-off',
    // 134 LT134.11: the gateway stopped: the words, both switches, no board.
    set: 'session=admin&settings=ok&gwroutes=unreachable',
    hash: '#/traffic',
    probe: ['gateway-tree', 'gateway-settings-link'],
    opens: [{ wait: '#gateway-routes-message' }],
    expect: [
      { selector: '#gateway-routes-message', text: S['gateway-routes-off'] },
      { selector: '#gateway-routes-message a[href="#/settings/gateway"][target="_blank"]', text: S['gateway-traffic-open-settings'], count: 1 },
      { selector: '.traffic-bar input[role="switch"]', count: 2 },
      { selector: '#gateway-routes .gateway-board', absent: true },
      // 138 SP138.13: no history link and no speeds in the window.
      { selector: 'main a[href="#/speeds"]', absent: true },
      { selector: '#gateway-speeds', absent: true },
    ],
  },
  {
    name: 'traffic-starting',
    // 134 LT134.11: the unit activating.
    set: 'session=admin&settings=gwactivating&gwroutes=unreachable',
    hash: '#/traffic',
    probe: 'gateway-tree',
    opens: [{ wait: '#gateway-routes-message' }],
    expect: [
      { selector: '#gateway-routes-message', text: S['gateway-routes-starting'] },
      { selector: '.traffic-bar input[role="switch"]', count: 2 },
      { selector: '#gateway-routes .gateway-board', absent: true },
    ],
  },
  {
    name: 'traffic-not-installed',
    // 134 LT134.13: the h1 alone, the words and the link home.
    set: 'session=admin&settings=nogateway&gwroutes=unreachable',
    hash: '#/traffic',
    expect: [
      { selector: 'main', text: S['gateway-traffic-not-installed'] },
      { selector: 'main h1', text: S['gateway-routes-title'] },
      { selector: 'main a[href="#/"]', text: S['not-found-home'], count: 1 },
      { selector: 'main input', absent: true },
    ],
  },
  {
    name: 'traffic-session-ended',
    // 134 LT134.15: a tree with numbers, then every route answers 401 (set by
    // the page itself, after the tree is there): the strip, Sign in, the tree.
    set: 'session=admin&settings=gwactive&gwkeys=empty&gwroutes=two&traffic=mix',
    hash: '#/traffic',
    clock: true,
    probe: 'gateway-tree',
    opens: [
      { wait: '#gateway-routes .gateway-serving >> nth=0', timeout: 15000 },
      { script: () => fetch('/__set?gwroutes=ended').then((r) => r.status) },
      {
        forward: 5000,
        response: '/api/gateway/routes',
        until: `#gateway-traffic-note:has-text("${S['gateway-traffic-session-ended']}")`,
        max: 3,
      },
      { wait: `.logs-strip button.secondary:has-text("${S['session-sign-in']}")` },
      { gone: '#gateway-routes .gateway-serving >> nth=0' },
      { wait: '#gateway-routes li.gateway-leaf >> nth=3' },
    ],
    expect: [{ selector: 'main h1', text: S['gateway-routes-title'] }],
  },
  {
    name: 'settings-gateway-traffic-link',
    // The user's change after brief 138: no link to the traffic window here;
    // the Overview's is the only way in. No tree on the page.
    set: 'session=admin&settings=gwactive&gwkeys=empty',
    hash: '#/settings/gateway',
    probe: 'gateway-switch-row',
    opens: [{ wait: '.gateway-switch a[href="#/logs/gateway"]' }],
    expect: [
      { selector: 'main a[href="#/traffic"]', absent: true },
      { selector: '#gateway-routes', absent: true },
    ],
  },
  {
    name: 'settings-gateway-keys-empty',
    // 61 GK.3, GK.6: no key: the empty sentence, then the +.
    set: 'session=admin&settings=ok&gwkeys=empty',
    hash: '#/settings/gateway',
    opens: [{ wait: '#gateway-keys-new' }],
    expect: [
      { selector: '#gateway-keys p', text: S['gateway-keys-empty'] },
      { selector: '#gateway-keys-new', count: 1 },
      { selector: '#gateway-keys table', absent: true },
    ],
  },
  {
    name: 'settings-gateway-keys-broken',
    // 61 GK.2: the record damaged: its reason in the list's place, Read
    // again, no +.
    set: 'session=admin&settings=ok&gwkeys=broken',
    hash: '#/settings/gateway',
    opens: [{ wait: `#gateway-keys button:has-text("${S['read-again']}")` }],
    expect: [
      { selector: '#gateway-keys p', text: S['api-api-key-record-invalid'].split('{0}')[0] },
      { selector: '#gateway-keys-new', absent: true },
      { selector: '#gateway-keys table', absent: true },
    ],
  },
  {
    name: 'settings-gateway-key-delete',
    // 61 GK.4: the first row's trash can opens its confirm row under it, the
    // focus on Cancel; at 320 px, two columns hidden, the question spans the
    // row and wraps inside the box (probe).
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    probe: 'gateway-keys-table',
    opens: [
      { click: '#gateway-key-delete-3f2a9c01', then: '#gateway-keys tr.confirm-row' },
      { wait: '#confirm-cancel:focus' },
      { wait: `#gateway-keys [role="group"] p:has-text("${S['gateway-key-delete-question'].split('{0}')[0]}")` },
    ],
    // `expect` is read before `opens`: the table proves the page loaded.
    expect: [
      { selector: '#gateway-keys table.gateway-keys tbody tr', count: 2 },
    ],
  },
  {
    name: 'settings-gateway-key-deleted',
    // 61 GK.5: Delete pressed: the row gone, the card's status says so, the
    // focus on the next row's trash can.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-key-delete-3f2a9c01', then: '#confirm-delete' },
      { click: '#confirm-delete', then: `#gateway-keys-status:has-text("${S['gateway-key-deleted'].split('{0}')[0]}")` },
      { gone: '#gateway-key-delete-3f2a9c01' },
      { wait: '#gateway-key-delete-0b71de44:focus' },
    ],
    expect: [
      { selector: '#gateway-keys table.gateway-keys tbody tr', count: 1 },
    ],
  },
  {
    name: 'settings-gateway-key-new',
    probe: 'form-in-view',
    view: { form: 'form[aria-labelledby="gateway-keys-new-heading"]', focus: 'first' },
    // 61 GK.7, GK.8: the + opens the form after it, the focus on Name; the
    // check serves on 127.0.0.1, a secure context, so no plain-HTTP note.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-keys-new', then: 'form[aria-labelledby="gateway-keys-new-heading"]' },
      { wait: '#gateway-key-name:focus' },
      { gone: '#gateway-key-plain-http' },
    ],
    expect: [{ selector: '#gateway-keys-new', count: 1 }],
  },
  {
    name: 'settings-gateway-key-plain-http',
    // 61 GK.8: the page made non-secure in place (the check cannot serve off
    // loopback): the form's Notice between Name and the buttons.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    opens: [
      { wait: '#gateway-keys-new' },
      { script: () => Object.defineProperty(window, 'isSecureContext', { value: false, configurable: true }) },
      { click: '#gateway-keys-new', then: 'form[aria-labelledby="gateway-keys-new-heading"]' },
      { wait: '#gateway-key-name:focus' },
      { wait: '#gateway-key-plain-http' },
    ],
    expect: [{ selector: '#gateway-keys-new', count: 1 }],
  },
  {
    name: 'settings-gateway-key-refused',
    // 61 GK.10: a 422 on the name: its words under Name, the focus on Name.
    set: 'session=admin&settings=ok&gwkeys=badname',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-keys-new', then: 'form[aria-labelledby="gateway-keys-new-heading"]' },
      { wait: '#gateway-key-name:focus' },
      { fill: '#gateway-key-name', value: 'bad' },
      { click: 'form[aria-labelledby="gateway-keys-new-heading"] button[type="submit"]', then: '#gateway-key-name-error' },
      { wait: '#gateway-key-name[aria-invalid="true"]:focus' },
    ],
    expect: [{ selector: '#gateway-keys-new', count: 1 }],
  },
  {
    name: 'settings-gateway-keys-full',
    // 61 GK.10: a 409 api-keys-full in the form's alert, the focus on Create.
    set: 'session=admin&settings=ok&gwkeys=full',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-keys-new', then: 'form[aria-labelledby="gateway-keys-new-heading"]' },
      { wait: '#gateway-key-name:focus' },
      { fill: '#gateway-key-name', value: 'opencode' },
      { click: 'form[aria-labelledby="gateway-keys-new-heading"] button[type="submit"]', then: `#gateway-keys form [role="alert"]:has-text("${S['api-api-keys-full'].split('{0}')[0]}")` },
      { wait: 'form[aria-labelledby="gateway-keys-new-heading"] button[type="submit"]:focus' },
    ],
    expect: [{ selector: '#gateway-keys-new', count: 1 }],
  },
  {
    name: 'settings-gateway-key-made',
    // 61 GK.11, GK.14: a 201: the shown-once panel in the form's place, the
    // focus on Copy, the 77-character key wrapping inside 320 px (probe).
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    probe: 'gateway-key-panel',
    opens: [
      { click: '#gateway-keys-new', then: 'form[aria-labelledby="gateway-keys-new-heading"]' },
      { wait: '#gateway-key-name:focus' },
      { fill: '#gateway-key-name', value: 'opencode' },
      { click: 'form[aria-labelledby="gateway-keys-new-heading"] button[type="submit"]', then: '#gateway-key-text' },
      { wait: '#gateway-key-copy:focus' },
    ],
    expect: [{ selector: '#gateway-keys-new', count: 1 }],
  },
  {
    name: 'settings-gateway-key-selected',
    // 61 GK.12: Copy with no clipboard: the key selected, the status says so,
    // the focus kept on Copy.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    probe: 'gateway-key-panel',
    opens: [
      { click: '#gateway-keys-new', then: 'form[aria-labelledby="gateway-keys-new-heading"]' },
      { wait: '#gateway-key-name:focus' },
      { fill: '#gateway-key-name', value: 'opencode' },
      { click: 'form[aria-labelledby="gateway-keys-new-heading"] button[type="submit"]', then: '#gateway-key-text' },
      { wait: '#gateway-key-copy:focus' },
      { script: () => Object.defineProperty(navigator, 'clipboard', { value: undefined, configurable: true }) },
      { click: '#gateway-key-copy', then: `#gateway-key-copy-status:has-text("${S['gateway-key-copy-selected'].slice(0, 20)}")` },
      { wait: '#gateway-key-copy:focus' },
    ],
    expect: [{ selector: '#gateway-keys-new', count: 1 }],
  },
  {
    name: 'settings-gateway-key-done',
    // 61 GK.13: Done: the panel and the key gone, the + takes the focus, the
    // list read again with the new key.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-keys-new', then: 'form[aria-labelledby="gateway-keys-new-heading"]' },
      { wait: '#gateway-key-name:focus' },
      { fill: '#gateway-key-name', value: 'opencode' },
      { click: 'form[aria-labelledby="gateway-keys-new-heading"] button[type="submit"]', then: '#gateway-key-text' },
      { wait: '#gateway-key-copy:focus' },
      { click: '#gateway-key-done', then: '#gateway-keys-new:focus' },
      { gone: '#gateway-key-made' },
      { wait: 'table.gateway-keys tbody tr >> nth=2' },
    ],
    expect: [{ selector: '#gateway-keys-new', count: 1 }],
  },
  {
    name: 'settings-gateway-open-network',
    // 68 NK.1, NK.2: no key, the gateway open to the network and switched on:
    // the warning Notice and its Create a key button in the keyless region
    // under the Switch.
    set: 'session=admin&settings=gwactive&gwopen=network&gwkeys=empty',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: '#settings-gateway-open p.notice', text: S['settings-gateway-open-network'] },
      { selector: '#settings-gateway-open-create', text: S['settings-gateway-open-create'] },
    ],
  },
  {
    name: 'settings-gateway-open-network-off',
    // 68 NK.3, decision 1: no key, the gateway open to the network but
    // switched off: the plain line before the click, no Notice and no button,
    // and the Switch's description names it last.
    set: 'session=admin&settings=ok&gwopen=network&gwkeys=empty',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: '#settings-gateway-open-note', text: S['settings-gateway-open-network-off'] },
      { selector: '#settings-gateway-open p.notice', absent: true },
      { selector: '#settings-gateway-open-create', absent: true },
      { selector: '#settings-gateway-switch[aria-describedby$="settings-gateway-open-note"]', count: 1 },
    ],
  },
  {
    name: 'settings-gateway-open-loopback',
    // 68 NK.4: no key, the gateway on the loopback bind: the calm note, no
    // Notice and no button, the Switch's description without the note.
    set: 'session=admin&settings=ok&gwopen=loopback',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: '#settings-gateway-open-note', text: S['settings-gateway-open-loopback'] },
      { selector: '#settings-gateway-open p.notice', absent: true },
      { selector: '#settings-gateway-open-create', absent: true },
      { selector: '#settings-gateway-switch[aria-describedby$="settings-gateway-open-note"]', absent: true },
    ],
  },
  {
    name: 'settings-gateway-open-create',
    // 68 NK.5: the warning's Create a key opens the keys card's form, the
    // focus on Name.
    set: 'session=admin&settings=gwactive&gwopen=network&gwkeys=empty',
    hash: '#/settings/gateway',
    opens: [
      { click: '#settings-gateway-open-create', then: 'form[aria-labelledby="gateway-keys-new-heading"]' },
      { wait: '#gateway-key-name:focus' },
    ],
    expect: [
      { selector: '#settings-gateway-open-create', count: 1 },
    ],
  },
  {
    name: 'settings-gateway-key-delete-last',
    // 68 NK.7: the one key's delete opened: the last key's question and the
    // network Notice (the gateway's bind reaches beyond the machine) inside
    // the confirm group.
    set: 'session=admin&settings=gwactive&gwkeys=one',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-key-delete-3f2a9c01', then: '#gateway-keys tr.confirm-row' },
      { wait: '#confirm-cancel:focus' },
      { wait: `#gateway-keys [role="group"] p:has-text("${S['gateway-key-delete-last-question'].split('{0}')[0]}")` },
      { wait: `#gateway-keys [role="group"] p.notice:has-text("${S['gateway-key-delete-last-network']}")` },
    ],
    // `expect` is read before `opens`: the one row proves the page loaded.
    expect: [
      { selector: '#gateway-keys table.gateway-keys tbody tr', count: 1 },
    ],
  },
  {
    name: 'settings-gateway-settings',
    // 68 GQ.2, GQ.3, 75 AT.3, 77 section 8: the limits section at rest, the
    // file holding no line: the five Default boxes ticked over the figures in
    // use (the stickiness showing 60 min), the keepalive box ticked with "On"
    // checked and disabled over the defaults (the idle 30 s, the line 60 s),
    // the memory line 32 x 32 = 1 GiB.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: 'main h2', text: S['settings-gateway-settings-title'] },
      { selector: '#gateway-settings-in-flight-box:checked', count: 1 },
      { selector: '#gateway-settings-queue-length-box:checked', count: 1 },
      { selector: '#gateway-settings-queue-wait-box:checked', count: 1 },
      { selector: '#gateway-settings-body-size-box:checked', count: 1 },
      { selector: '#gateway-settings-affinity-ttl-box:checked', count: 1 },
      { selector: '#gateway-settings-affinity-ttl-control[value="60"]', count: 1 },
      { selector: '#gateway-settings-keepalive-box:checked', count: 1 },
      { selector: '#gateway-settings-keepalive-control:checked[disabled]', count: 1 },
      { selector: '#gateway-settings-keepalive-idle-control[value="30"]', count: 1 },
      { selector: '#gateway-settings-keepalive-time', text: S['settings-gateway-keepalive-time'].replace('{0}', '60') },
      { selector: '#gateway-settings-memory', text: '1 GiB' },
      { selector: '#gateway-settings-queue-off', absent: true },
    ],
  },
  {
    name: 'settings-gateway-settings-running',
    // 68 GQ.4: the gateway running: the restart note before Save and Save's
    // restart verb.
    set: 'session=admin&settings=gwactive',
    hash: '#/settings/gateway',
    probe: 'gateway-section-end',
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: '#gateway-settings-restart-note', text: S['settings-gateway-restart-note'] },
      { selector: '#gateway-settings-save', text: S['settings-gateway-settings-save-restart'] },
    ],
  },
  {
    name: 'settings-gateway-settings-set',
    // 68 GQ.2, GQ.3, 75 AT.3, 77 section 8: the file holding lines
    // (`gwrow=set`, every figure's value a string as the bff sends them): the
    // five boxes unticked over them (the stickiness 7200 s reading 120 min,
    // Requests in flight reading the string "48" as 48, KA.1), the keepalive
    // box unticked with "On" checked and enabled over 120, 15 and 5 (the line
    // 195 s), the queue-off line over the 0, the memory line 48 x 64 = 3 GiB.
    set: 'session=admin&settings=ok&gwrow=set',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: '#gateway-settings-in-flight-box:not(:checked)', count: 1 },
      { selector: '#gateway-settings-in-flight-control[value="48"]', count: 1 },
      { selector: '#gateway-settings-queue-length-box:not(:checked)', count: 1 },
      { selector: '#gateway-settings-queue-wait-box:not(:checked)', count: 1 },
      { selector: '#gateway-settings-body-size-box:not(:checked)', count: 1 },
      { selector: '#gateway-settings-affinity-ttl-box:not(:checked)', count: 1 },
      { selector: '#gateway-settings-affinity-ttl-control[value="120"]', count: 1 },
      { selector: '#gateway-settings-keepalive-box:not(:checked)', count: 1 },
      { selector: '#gateway-settings-keepalive-control:checked:not([disabled])', count: 1 },
      { selector: '#gateway-settings-keepalive-idle-control[value="120"]', count: 1 },
      { selector: '#gateway-settings-keepalive-interval-control[value="15"]', count: 1 },
      { selector: '#gateway-settings-keepalive-count-control[value="5"]', count: 1 },
      { selector: '#gateway-settings-keepalive-time', text: S['settings-gateway-keepalive-time'].replace('{0}', '195') },
      { selector: '#gateway-settings-queue-off', text: S['settings-gateway-queue-off'] },
      { selector: '#gateway-settings-memory', text: '3 GiB' },
    ],
  },
  {
    name: 'settings-gateway-settings-check',
    // 68 GQ.6: 5000 typed over Requests in flight, past the 1024 bound: Save
    // marks the field with the number error and the section's alert, the
    // focus on the input, and nothing is sent.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-settings-in-flight-box', then: '#gateway-settings-in-flight-control:not([disabled])' },
      { fill: '#gateway-settings-in-flight-control', value: '5000', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-in-flight-error' },
      { wait: `main p[role="alert"]:has-text("${S['save-invalid'].slice(0, 20)}")` },
      { wait: '#gateway-settings-in-flight-control:focus' },
    ],
    expect: [
      { selector: '#gateway-settings-memory', text: '1 GiB' },
    ],
  },
  {
    name: 'settings-gateway-settings-refused',
    // 68 GQ.8: the save refused 422 gateway-in-flight-invalid (the stub's
    // fixed refusal of 2000): the error under Requests in flight with the
    // refused value, the focus on its input, nothing saved.
    set: 'session=admin&settings=ok&gqput=inflight',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-settings-in-flight-box', then: '#gateway-settings-in-flight-control:not([disabled])' },
      { fill: '#gateway-settings-in-flight-control', value: '64', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-in-flight-error' },
      { wait: '#gateway-settings-in-flight-error:has-text("2000")' },
      { wait: '#gateway-settings-in-flight-control:focus' },
    ],
    expect: [
      { selector: '#gateway-settings-memory', text: '1 GiB' },
    ],
  },
  {
    name: 'settings-gateway-affinity-ttl-odd',
    // 75 AT.4: the file holding a stickiness line that is not a whole number
    // of minutes (`gwrow=odd`, 90 s): the box unticked, the input showing 2
    // (90 s rounded to minutes), and the exact line under it naming the 90 s.
    set: 'session=admin&settings=ok&gwrow=odd',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: '#gateway-settings-affinity-ttl-box:not(:checked)', count: 1 },
      { selector: '#gateway-settings-affinity-ttl-control[value="2"]', count: 1 },
      { selector: '#gateway-settings-affinity-ttl-exact', text: S['settings-gateway-affinity-ttl-exact'].replace('{0}', '90') },
    ],
  },
  {
    name: 'settings-gateway-affinity-ttl-check',
    // 75 AT.6: 2000 typed over the stickiness, past the 1440 bound: Save marks
    // the field with the number error and the section's alert, the focus on the
    // input, and nothing is sent.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-settings-affinity-ttl-box', then: '#gateway-settings-affinity-ttl-control:not([disabled])' },
      { fill: '#gateway-settings-affinity-ttl-control', value: '2000', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-affinity-ttl-error' },
      { wait: `main p[role="alert"]:has-text("${S['save-invalid'].slice(0, 20)}")` },
      { wait: '#gateway-settings-affinity-ttl-control:focus' },
    ],
    expect: [
      { selector: '#gateway-settings-memory', text: '1 GiB' },
    ],
  },
  {
    name: 'settings-gateway-affinity-ttl-refused',
    // 75 AT.7: the save refused 422 gateway-affinity-ttl-invalid (the stub's
    // fixed refusal of 60000 s): the error under Conversation stickiness with
    // the refused seconds, the focus on its input, nothing saved.
    set: 'session=admin&settings=ok&gqput=ttl',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-settings-affinity-ttl-box', then: '#gateway-settings-affinity-ttl-control:not([disabled])' },
      { fill: '#gateway-settings-affinity-ttl-control', value: '1000', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-affinity-ttl-error' },
      { wait: '#gateway-settings-affinity-ttl-error:has-text("60000")' },
      { wait: '#gateway-settings-affinity-ttl-control:focus' },
    ],
    expect: [
      { selector: '#gateway-settings-memory', text: '1 GiB' },
    ],
  },
  {
    name: 'settings-gateway-keepalive-off',
    // 77 KA.5, section 8: `gwrow=kaoff`, the keepalive line false: "On"
    // unchecked, the three fields disabled with their values (the idle 120 s),
    // the off line under them. Shot at 1280 and 320 px for the disabled
    // drawing (every state runs at both widths).
    set: 'session=admin&settings=ok&gwrow=kaoff',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: '#gateway-settings-keepalive-control:not(:checked)', count: 1 },
      { selector: '#gateway-settings-keepalive-idle-box[disabled]', count: 1 },
      { selector: '#gateway-settings-keepalive-idle-control[disabled][value="120"]', count: 1 },
      { selector: '#gateway-settings-keepalive-time', text: S['settings-gateway-keepalive-time-off'] },
    ],
  },
  {
    name: 'settings-gateway-keepalive-check',
    // 77 KA.7, section 8: 5 typed over the keepalive idle time, under the 10 s
    // bound: Save marks the field with the number error and the section's
    // alert, the focus on the input, and nothing is sent.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-settings-keepalive-idle-box', then: '#gateway-settings-keepalive-idle-control:not([disabled])' },
      { fill: '#gateway-settings-keepalive-idle-control', value: '5', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-keepalive-idle-error' },
      { wait: `main p[role="alert"]:has-text("${S['save-invalid'].slice(0, 20)}")` },
      { wait: '#gateway-settings-keepalive-idle-control:focus' },
    ],
    expect: [
      { selector: '#gateway-settings-memory', text: '1 GiB' },
    ],
  },
  {
    name: 'settings-gateway-keepalive-check-off',
    // 77 KA.7, section 8: the keepalive box unticked, the idle box unticked
    // with 5 typed under the 10 s bound, "On" unchecked so the fields are
    // disabled: Save runs the check on the disabled field (KA.6 sends it), its
    // marks stay on the input and the focus goes to "On".
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-settings-keepalive-box', then: '#gateway-settings-keepalive-control:checked' },
      { click: '#gateway-settings-keepalive-idle-box', then: '#gateway-settings-keepalive-idle-control:not([disabled])' },
      { fill: '#gateway-settings-keepalive-idle-control', value: '5', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-keepalive-control', then: '#gateway-settings-keepalive-idle-control[disabled]' },
      { click: '#gateway-settings-save', then: '#gateway-settings-keepalive-idle-error' },
      { wait: `main p[role="alert"]:has-text("${S['save-invalid'].slice(0, 20)}")` },
      { wait: '#gateway-settings-keepalive-control:focus' },
    ],
    expect: [
      { selector: '#gateway-settings-memory', text: '1 GiB' },
    ],
  },
  {
    name: 'settings-gateway-keepalive-refused',
    // 77 KA.8, section 8: the save refused 422 gateway-keepalive-idle-invalid
    // (the stub's fixed refusal of 9 s): the error under the keepalive idle
    // time with the refused value, the focus on its input, nothing saved.
    set: 'session=admin&settings=ok&gqput=kaidle',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-settings-keepalive-idle-box', then: '#gateway-settings-keepalive-idle-control:not([disabled])' },
      { fill: '#gateway-settings-keepalive-idle-control', value: '20', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-save', then: '#gateway-settings-keepalive-idle-error' },
      { wait: '#gateway-settings-keepalive-idle-error:has-text("9")' },
      { wait: '#gateway-settings-keepalive-idle-control:focus' },
    ],
    expect: [
      { selector: '#gateway-settings-memory', text: '1 GiB' },
    ],
  },
  {
    name: 'settings-gateway-settings-max',
    // 68 GQ.13: 1024 and 1024 typed, the memory line 1 TiB past the node's
    // 64 GiB of RAM (the stub's `ram` at its default): the same element drawn
    // as a Notice. The production read of GET /api/node/devices lands with
    // GQ5b; until then the line stays plain and this state is red, as it asks.
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-settings-in-flight-box', then: '#gateway-settings-in-flight-control:not([disabled])' },
      { fill: '#gateway-settings-in-flight-control', value: '1024', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-body-size-box', then: '#gateway-settings-body-size-control:not([disabled])' },
      { fill: '#gateway-settings-body-size-control', value: '1024', then: '#gateway-settings-save:not([aria-disabled])' },
      { wait: '#gateway-settings-memory.notice:has-text("1 TiB")' },
    ],
    expect: [
      { selector: '#gateway-settings-memory', text: '1 GiB' },
    ],
  },
  {
    name: 'settings-gateway-settings-ram-unknown',
    // 68 GQ.13: the node's RAM unknown (`ram=zero`, the host's "no figure"):
    // 1024 and 1024 typed, the memory line stays the plain one at 1 TiB, no
    // Notice.
    set: 'session=admin&settings=ok&ram=zero',
    hash: '#/settings/gateway',
    opens: [
      { click: '#gateway-settings-in-flight-box', then: '#gateway-settings-in-flight-control:not([disabled])' },
      { fill: '#gateway-settings-in-flight-control', value: '1024', then: '#gateway-settings-save:not([aria-disabled])' },
      { click: '#gateway-settings-body-size-box', then: '#gateway-settings-body-size-control:not([disabled])' },
      { fill: '#gateway-settings-body-size-control', value: '1024', then: '#gateway-settings-save:not([aria-disabled])' },
      { wait: '#gateway-settings-memory:not(.notice):has-text("1 TiB")' },
    ],
    expect: [
      { selector: '#gateway-settings-memory', text: '1 GiB' },
    ],
  },
  {
    name: 'settings-gateway-stale',
    // 63 SL.1 to SL.3, SL.12: the poll's first read answers, every later one
    // is 503: from the read 15 s after the last good answer the stale-state
    // line shows under the Switch, its time a `time[datetime]`, the Switch,
    // its word and the state kept. The clock (Playwright's) moves 5 s per
    // poll, so the 15 s take no real time. The empty region has no height, so
    // it is not a marker (a marker is awaited visible): the chain's `until`
    // reads it once it holds the line.
    set: 'session=admin&settings=ok&stale=on',
    hash: '#/settings/gateway',
    clock: true,
    // 80.2a: while the stale line shows, the Switch's state word and dot draw in
    // the muted inactive colour beside the row geometry `gateway-switch-row` pins.
    probe: ['gateway-switch-row', 'stale-muted'],
    opens: [
      { wait: 'table.gateway-keys tbody tr >> nth=1' },
      {
        forward: 5000,
        response: '/api/gateway/enabled',
        until: '.gateway-switch + div.stale-state[role="status"] p.notice',
        max: 6,
      },
      { wait: `div.stale-state[role="status"] p.notice:has-text("${S['stale-state'].split('{0}')[0]}") time[datetime]` },
    ],
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: '#settings-gateway-switch:not(:checked)', count: 1 },
      { selector: '#settings-gateway-word', text: S['instances-boot-off'] },
      { selector: '#settings-gateway-state', text: S['instance-state-inactive'] },
    ],
  },
  {
    // Brief 131 UL131.11: the Overview's first read of the list answers, every
    // later one is 503: the tiles stay, the line 15 s later.
    name: 'instances-stale',
    set: 'session=admin&stale=on',
    hash: '#/',
    clock: true,
    opens: [
      { wait: 'li.tile' },
      {
        forward: 5000,
        response: '/api/instances',
        until: 'div.stale-state[role="status"] p.notice',
        max: 6,
      },
      { wait: `div.stale-state p.notice:has-text("${S['stale-state'].split('{0}')[0]}") time[datetime]` },
    ],
    expect: [{ selector: 'li.tile' }],
  },
  {
    name: 'instance-stale',
    // 63 SL.8, SL.12: the instance page's first read of GET /api/instances
    // answers, every later one is 503: the idle poll's read 15 s after it
    // shows the line right after the state paragraph, the state kept.
    set: 'session=admin&stale=on',
    hash: '#/instances/default',
    clock: true,
    // 80.2a and 80.2b: the running state word and its dot draw in the muted
    // inactive colour while the line shows, and the stale Notice takes the hints'
    // reading width instead of stretching across the header.
    probe: ['stale-muted', 'instance-notice'],
    opens: [
      { wait: '.instance-header .instance-state-row:has(+ div.stale-state[role="status"])' },
      {
        forward: 5000,
        response: '/api/instances',
        until: '.instance-header div.stale-state[role="status"] p.notice',
        max: 6,
      },
      { wait: `.instance-header div.stale-state p.notice:has-text("${S['stale-state'].split('{0}')[0]}") time[datetime]` },
    ],
    expect: [{ selector: '#page-heading', text: DEFAULT_NAME }],
  },
  {
    name: 'downloads-stale',
    // 63 SL.10, SL.12: the running job's first read answers, every later
    // poll is 503: the 2 s poll's read 16 s after it shows the line after the
    // figures and before Cancel, the bar kept.
    set: 'session=admin&downloads=running&stale=on',
    hash: '#/profiles/model',
    clock: true,
    opens: [
      { wait: `main section.download-panel button:has-text("${S['download-cancel']}")` },
      {
        forward: 2000,
        response: '/api/downloads',
        until: 'section.download-panel div.stale-state[role="status"] p.notice',
        max: 10,
      },
      { wait: `section.download-panel div.stale-state p.notice:has-text("${S['stale-state'].split('{0}')[0]}") time[datetime]` },
    ],
    expect: [{ selector: 'main progress', message: 'the bar of the running job' }],
  },
  {
    name: 'hf-wait-stale',
    // 63 SL.11, SL.12: the pending flow's first read answers, every later
    // poll is 503: the 5 s poll's read 15 s after it shows the line after the
    // note and before Cancel, the code kept.
    set: 'session=admin&node=ok&hf=pending&stale=on',
    hash: '#/node',
    clock: true,
    opens: [
      { wait: '.hf-wait p:has(+ div.stale-state[role="status"])' },
      {
        forward: 5000,
        response: '/api/hf/account',
        until: '.hf-wait div.stale-state[role="status"] p.notice',
        max: 6,
      },
      { wait: `.hf-wait div.stale-state p.notice:has-text("${S['stale-state'].split('{0}')[0]}") time[datetime]` },
    ],
    expect: [
      { selector: 'h3', text: S['hf-wait-title'] },
      { selector: 'main strong', text: 'ABCDEFGH-IJKLMNOP' },
    ],
  },
  {
    name: 'settings-gateway-active',
    // 58 GS.2, GS.9: on and running on a non-loopback address: the Switch
    // checked, the state Running. 68 GQ.1: the section's reach line says the
    // exposure the old Address row and its network note named.
    set: 'session=admin&settings=gwactive',
    hash: '#/settings/gateway',
    probe: 'gateway-switch-row',
    expect: [
      { selector: '#settings-gateway-switch:checked', count: 1 },
      { selector: '#settings-gateway-word', text: S['instances-boot-on'] },
      { selector: '#settings-gateway-state', text: S['instance-state-active'] },
      { selector: '#gateway-settings-reach', text: S['bind-reach-network'] },
      { selector: 'main p.intro', text: S['instance-address-local'], absent: true },
      // 60 CU.2: the wildcard 0.0.0.0 shown as the page's host (the check
      // serves on 127.0.0.1).
      { selector: '#settings-gateway-client-url', text: 'http://127.0.0.1:23600/v1' },
    ],
  },
  {
    name: 'settings-gateway-activating',
    // 58 GS.2: still starting at arrival: checked, On, Starting, no note.
    set: 'session=admin&settings=gwactivating',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#settings-gateway-switch:checked', count: 1 },
      { selector: '#settings-gateway-state', text: S['instance-state-activating'] },
      { selector: '#settings-gateway-note', absent: true },
    ],
  },
  {
    name: 'settings-gateway-failed-loaded',
    // 58 GS.6: a failed start found at arrival: the plain note, no alert.
    set: 'session=admin&settings=gwfailed',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#settings-gateway-state', text: S['instance-state-failed'] },
      { selector: '#settings-gateway-note', text: S['settings-gateway-failed-note'].slice(0, 30) },
      { selector: 'main [role="alert"]', absent: true },
    ],
  },
  {
    name: 'settings-gateway-live',
    // 59 GL.11: the poll (GET /api/gateway/enabled, every 5 s from the
    // previous answer) sees the gateway started outside the page at its
    // second read, about 10 s in: the Switch stays off, the state reads
    // Running, the status says the settled change once, the note explains.
    // The waits run after the state's `expect`, which sees the arrival.
    set: 'session=admin&settings=ok&gwlive=flip',
    hash: '#/settings/gateway',
    opens: [
      { wait: '#settings-gateway-switch' },
      { sleep: 8000 },
      { wait: `#settings-gateway-status:has-text("${S['settings-gateway-changed'].split('{0}')[0]}")` },
      { wait: `#settings-gateway-note:has-text("${S['settings-gateway-started-by-hand'].slice(0, 30)}")` },
      { wait: `#settings-gateway-state:has-text("${S['instance-state-active']}")` },
      { wait: '#settings-gateway-switch:not(:checked)' },
      { wait: `#settings-gateway-word:has-text("${S['instances-boot-off']}")` },
    ],
    // The arrival, before the poll moves anything (`expect` is read at load).
    expect: [
      { selector: '#settings-gateway-state', text: S['instance-state-inactive'] },
      { selector: 'main [role="alert"]', absent: true },
    ],
  },
  {
    name: 'settings-gateway-turn-on',
    // 58 GS.3, GS.5: the Switch turned on: activating, then the read-back
    // settles on active; the status says so and the focus stays on the Switch.
    set: 'session=admin&settings=ok&gatewayput=ok',
    hash: '#/settings/gateway',
    opens: [
      { click: '#settings-gateway-switch', then: `#settings-gateway-status:has-text("${S['settings-gateway-turned-on'].slice(0, 25)}")` },
      { wait: '#settings-gateway-switch:checked:focus:not([aria-disabled])' },
      { wait: `#settings-gateway-state:has-text("${S['instance-state-active']}")` },
    ],
    expect: [],
  },
  {
    name: 'settings-gateway-turn-on-failed',
    // 58 GS.5: the start failed: the alert after the action, no status text.
    set: 'session=admin&settings=ok&gatewayput=failed',
    hash: '#/settings/gateway',
    opens: [
      { click: '#settings-gateway-switch', then: `#settings-gateway-alert:has-text("${S['settings-gateway-failed'].slice(0, 30)}")` },
      { wait: `#settings-gateway-state:has-text("${S['instance-state-failed']}")` },
      { gone: '#settings-gateway-note' },
    ],
    expect: [],
  },
  {
    name: 'settings-gateway-refused',
    // 58 GS.8: the manager unreachable: the Switch back off, the alert, the
    // focus on the Switch.
    set: 'session=admin&settings=ok&gatewayput=down',
    hash: '#/settings/gateway',
    opens: [
      { click: '#settings-gateway-switch', then: `#settings-gateway-alert:has-text("${S['api-client-unavailable'].slice(0, 25)}")` },
      { wait: '#settings-gateway-switch:not(:checked):focus' },
    ],
    expect: [],
  },
  {
    name: 'settings-gateway-gone',
    // 58 GS.8: the 422 gateway-not-installed: the page reads again and the
    // not-installed paragraph takes the focus.
    set: 'session=admin&settings=ok&gatewayput=notinstalled',
    hash: '#/settings/gateway',
    opens: [
      { click: '#settings-gateway-switch', then: `main p[tabindex="-1"]:focus:has-text("${S['settings-gateway-not-installed'].slice(0, 25)}")` },
    ],
    expect: [],
  },
  {
    name: 'settings-gateway-no-gateway',
    // 36 NS3b.9: the gateway not installed: its sentence, and no list.
    // 62 GE.6: the deep link keeps that view; the nav has no Gateway entry and
    // no link is current.
    set: 'session=admin&settings=nogateway',
    hash: '#/settings/gateway',
    expect: [
      { selector: '#page-heading', text: S['settings-gateway-title'] },
      { selector: 'main p', text: S['settings-gateway-not-installed'] },
      { selector: 'main dl', absent: true },
      { selector: '#settings-gateway-client-url', absent: true },
      { selector: '#gateway-keys', absent: true },
      { selector: 'nav a[href="#/settings/gateway"]', absent: true },
      { selector: 'nav [aria-current]', absent: true },
    ],
  },
  {
    name: 'settings-gateway-client-url-long',
    // 60 CU.9: the longest IPv6 address: the URL breaks anywhere rather than
    // scrolling at 320 px, the button inside the viewport (probe).
    set: 'session=admin&settings=gwv6long',
    hash: '#/settings/gateway',
    probe: ['gateway-client-url-row', 'gateway-url-port'],
    expect: [
      { selector: '#settings-gateway-client-url', text: 'http://[2001:db8:1234:5678:9abc:def0:1234:5678]:23600/v1' },
    ],
  },
  {
    name: 'settings-gateway-client-url-copy',
    // 60 CU.5, CU.6: a press says how it went (copied, or the URL selected:
    // headless clipboard permission differs by engine), the focus staying on
    // the button; at 1280 px the label, the URL and the button share a centre
    // (probe, CU.9).
    set: 'session=admin&settings=ok',
    hash: '#/settings/gateway',
    probe: 'gateway-client-url-row',
    opens: [
      { click: '#settings-gateway-client-url-copy', then: '#settings-gateway-client-url-status:not(:empty)' },
      { wait: '#settings-gateway-client-url-copy:focus' },
    ],
    expect: [],
  },
  {
    // Brief 71 (LV7U) as 129 LW129.8, .11 and .16 amend it: the log's window:
    // the bar and the box alone, the box ending at the window's bottom. The
    // stream is held quiet and open (`hold`: it never goes idle).
    name: 'logs-lines',
    set: 'session=admin&list=many&logs=lines&logstream=held',
    hash: '#/logs/instance/default',
    hold: true,
    expect: [
      { selector: '#page-heading', text: S['logs-title'].replace('{0}', OWNED_LABEL) },
      { selector: '.logs-bar' },
      { selector: '.banner', absent: true },
      { selector: '.nav', absent: true },
      { selector: '.logs-box' },
      { selector: '.log-line', count: 6, message: 'the six lines of LOG_LINES' },
    ],
    opens: [{ script: LOG_AT_BOTTOM }, { wait: 'body[data-log-at-bottom]' }],
  },
  {
    // Brief 129 LW129.12: the 64-character name in the bar.
    name: 'logs-long-name',
    set: 'session=admin&list=many&logstream=held',
    hash: `#/logs/instance/${MANY_ID}`,
    hold: true,
    expect: [
      { selector: '#page-heading', text: LONG_LABEL },
      { selector: '.logs-box' },
    ],
  },
  {
    // Brief 129 LW129.13: the filter filled: the count and the clear button.
    name: 'logs-filter',
    set: 'session=admin&logs=lines&logstream=held',
    hash: '#/logs/instance/default',
    hold: true,
    expect: [{ selector: '.log-line' }],
    opens: [
      { fill: '#logs-filter', value: 'e', then: '.logs-count' },
      { wait: `.logs-filter-row button:has-text("${S['logs-filter-clear']}")` },
    ],
  },
  {
    // Brief 71 section 6 (Truncated): `logs=truncated` answers the lines with
    // the flag on, the note first in the box.
    name: 'logs-truncated',
    set: 'session=admin&logs=truncated&logstream=held',
    hash: '#/logs/instance/default',
    hold: true,
    expect: [
      { selector: '#page-heading', text: S['logs-title'].replace('{0}', DEFAULT_NAME) },
      { selector: '.logs-note', text: S['logs-truncated'] },
      { selector: '.logs-box' },
    ],
  },
  {
    // Brief 71 section 6 (Empty log): `logs=empty` answers no lines, the
    // empty words in the box.
    name: 'logs-empty',
    set: 'session=admin&logs=empty&logstream=held',
    hash: '#/logs/instance/default',
    hold: true,
    expect: [
      { selector: '#page-heading', text: S['logs-title'].replace('{0}', DEFAULT_NAME) },
      { selector: '.logs-box .muted', text: S['logs-empty'] },
    ],
  },
  {
    // Brief 71 section 6 (Unknown log), LG.1: a rest that is no log of this
    // node: the words alone, and the bff is asked nothing.
    name: 'logs-unknown-route',
    set: 'session=admin',
    hash: '#/logs/zzz',
    expect: [
      { selector: '#page-heading', text: S['logs-window-unknown'] },
      { selector: 'main p', text: S['api-log-unknown'] },
    ],
  },
  {
    // Brief 71 section 6 (Unknown log), LG.11: the 404 log-unknown of a log
    // the node does not keep: the words in place of the tail, no Read again.
    name: 'logs-404',
    set: 'session=admin&logs=404',
    hash: '#/logs/instance/default',
    expect: [
      { selector: '#page-heading', text: S['logs-title'].replace('{0}', DEFAULT_NAME) },
      { selector: 'main p', text: S['api-log-unknown'] },
    ],
  },
  {
    // Brief 71 section 6 (Reader down): the 503 log-unavailable: the words and
    // the Read again.
    name: 'logs-unavailable',
    set: 'session=admin&logs=unavailable',
    hash: '#/logs/instance/default',
    expect: [
      { selector: '#page-heading', text: S['logs-title'].replace('{0}', DEFAULT_NAME) },
      { selector: 'main p', text: S['api-log-unavailable'] },
      {
        selector: `main button:has-text("${S['read-again']}")`,
        message: 'Read again follows the refusal',
      },
    ],
  },
  {
    // Brief 71 section 6 (Failed): the read failed (the stub's 502): the words
    // and the Read again.
    name: 'logs-failed',
    set: 'session=admin&logs=failed',
    hash: '#/logs/instance/default',
    expect: [
      { selector: '#page-heading', text: S['logs-title'].replace('{0}', DEFAULT_NAME) },
      { selector: 'main p', text: S['logs-failed'] },
      {
        selector: `main button:has-text("${S['read-again']}")`,
        message: 'Read again follows the refusal',
      },
    ],
  },
  {
    // Brief 71 section 6 (Loading): `logs=held` keeps the tail read open, so
    // the page is the toolbar with its aria-disabled Download, the loading text
    // in the DOM and, 300 ms in, the box's skeleton.
    name: 'logs-loading',
    set: 'session=admin&logs=held',
    hash: '#/logs/instance/default',
    hold: true,
    expect: [
      { selector: '#page-heading', text: S['logs-title'].replace('{0}', DEFAULT_NAME) },
      { selector: '.logs-bar button[aria-disabled="true"]', text: S['logs-download'] },
      { selector: '[role="status"]', text: S['logs-loading'] },
      { selector: 'main .logs-skeleton' },
    ],
  },
  {
    // Brief 71 LG.12: the instance page links to its log, "Show log", one
    // click from the page, in every state of the instance.
    name: 'instance-show-log',
    set: 'session=admin',
    hash: '#/instances/default',
    expect: [
      { selector: '#page-heading' },
      {
        selector: 'main a[href="#/logs/instance/default"]',
        text: S['instance-show-log'],
      },
      { selector: 'main a[href="#/logs/instance/default"] .visually-hidden', text: S['logs-opens-window'] },
    ],
  },
  {
    // Brief 71 LG.21 to LG.23 as 129 LW129.17 amends them: On at arrival, the
    // new lines at the box's end (`logstream=lines`, the stream held open).
    name: 'logs-follow',
    set: 'session=admin&logs=lines&logstream=lines',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [
      // Six lines of the tail, three of the stream.
      { wait: '.log-line >> nth=8' },
      { wait: '#logs-follow:checked' },
      { script: LOG_AT_END },
      { wait: 'body[data-log-at-end]' },
    ],
    expect: [{ selector: '#logs-follow' }, { selector: '.log-line' }],
  },
  {
    // Brief 129 LW129.19: a hidden window with no animation frame still gets
    // the late lines and stays at the end.
    name: 'logs-follow-hidden',
    set: 'session=admin&logs=many&logstream=late',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [
      { wait: '.log-line' },
      {
        script: `Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
  document.dispatchEvent(new Event('visibilitychange'));
  window.requestAnimationFrame = () => 0`,
      },
      // 84 lines of the tail, three of the stream.
      { wait: '.log-line >> nth=86' },
      { script: LOG_AT_END },
      { wait: 'body[data-log-at-end]' },
    ],
    expect: [{ selector: '#logs-follow' }, { selector: '.log-line' }],
  },
  {
    // Brief 71 LG.24, LG.25: the box scrolled up before the lines arrive
    // (`logstream=late`): Jump to newest under the box, with its count.
    name: 'logs-follow-jump',
    set: 'session=admin&logs=many&logstream=late',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [
      { wait: '.log-line' },
      // Scrolled once the font is in and the lines have their height.
      {
        script: `document.fonts.ready.then(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))).then(() => {
  document.querySelector('.logs-box').scrollTop = 0
})`,
      },
      { wait: `.logs-box + button:has-text("${S['logs-jump']}")` },
      { wait: `.logs-box + button:has-text("${S['logs-jump-count'].replace('{0}', '3')}")` },
      { wait: '#logs-follow:not(:checked)' },
    ],
    expect: [{ selector: '#logs-follow' }, { selector: '.log-line' }],
  },
  {
    // Brief 129 LW129.18a: a 10 px step up turns Follow off and the view stays.
    name: 'logs-follow-small',
    set: 'session=admin&logs=many&logstream=held',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [
      { wait: '.log-line' },
      {
        script: `document.fonts.ready.then(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))).then(() => {
  const box = document.querySelector('.logs-box')
  box.scrollTop -= 10
  setTimeout(() => {
    if (Math.abs(box.scrollHeight - box.scrollTop - box.clientHeight - 10) <= 1)
      document.body.dataset.logStayed = ''
  }, 200)
})`,
      },
      { wait: '#logs-follow:not(:checked)' },
      { wait: 'body[data-log-stayed]' },
    ],
    expect: [{ selector: '#logs-follow' }, { selector: '.log-line' }],
  },
  {
    // Brief 129 LW129.18d: the switch turns Follow on again, at the end.
    name: 'logs-follow-switch',
    set: 'session=admin&logs=many&logstream=late',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [
      { wait: '.log-line' },
      // Scrolled once the font is in and the lines have their height.
      {
        script: `document.fonts.ready.then(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))).then(() => {
  document.querySelector('.logs-box').scrollTop = 0
})`,
      },
      { wait: `.logs-box + button:has-text("${S['logs-jump-count'].replace('{0}', '3')}")` },
      { click: '#logs-follow', then: '#logs-follow:checked' },
      { wait: '.logs-box:not(:has(+ button))' },
      { script: LOG_AT_END },
      { wait: 'body[data-log-at-end]' },
    ],
    expect: [{ selector: '#logs-follow' }, { selector: '.log-line' }],
  },
  {
    // Brief 71 LG.26: the row of skipped lines.
    name: 'logs-follow-gap',
    set: 'session=admin&logs=lines&logstream=gap',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [{ wait: `.log-gap:has-text("${S['logs-gap']}")` }],
    expect: [{ selector: '#logs-follow' }, { selector: '.log-line' }],
  },
  {
    // Brief 129 LW129.21 to .23: a stream that ends and whose next try is
    // refused: the strip, the switch still On.
    name: 'logs-follow-lost',
    probe: 'strip-icon',
    set: 'session=admin&logs=lines&logstream=lost503',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [
      { wait: `.logs-strip:has-text("${S['api-log-unavailable']}")` },
      { wait: '#logs-follow:checked' },
    ],
    expect: [{ selector: '#logs-follow' }, { selector: '.log-line' }],
  },
  {
    // Brief 129 LW129.25: the session's streams are taken (429).
    name: 'logs-follow-full',
    probe: 'strip-icon',
    set: 'session=admin&logs=lines&logstream=429',
    hash: '#/logs/instance/default',
    opens: [
      { wait: `.logs-strip:has-text("${S['api-log-streams-full']}")` },
      { wait: '#logs-follow:checked' },
    ],
    expect: [{ selector: '#logs-follow' }, { selector: '.log-line' }],
  },
  {
    // Brief 129 LW129.28: the session ended under the lines.
    name: 'logs-session-ended',
    probe: 'strip-icon',
    set: 'session=admin&logs=lines&logstream=401',
    hash: '#/logs/instance/default',
    expect: [{ selector: '.log-line' }],
    opens: [
      { wait: `.logs-strip:has-text("${S['logs-session-ended']}")` },
      { wait: `.logs-strip button:has-text("${S['session-sign-in']}")` },
    ],
  },
  {
    // Brief 129 LW129.28: the sign-in dialog over the log window, whole inside
    // the window at 320 px too.
    name: 'logs-sign-in-dialog',
    set: 'session=admin&logs=lines&logstream=401',
    hash: '#/logs/instance/default',
    expect: [{ selector: '.log-line' }],
    opens: [
      { click: `.logs-strip button:has-text("${S['session-sign-in']}")`, then: 'dialog[open]' },
      {
        script: `const r = document.querySelector('dialog[open]').getBoundingClientRect()
  if (r.left >= 0 && r.right <= document.documentElement.clientWidth)
    document.body.dataset.dialogInside = ''`,
      },
      { wait: 'body[data-dialog-inside]' },
    ],
  },
  {
    // Brief 71 LG.24: the reader at the end without having scrolled stays
    // there when the lines wrap anew (a late font).
    name: 'logs-follow-end-rewrap',
    set: 'session=admin&logs=many&logstream=held',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [
      { wait: '.log-line' },
      { script: "document.documentElement.style.fontSize = '150%'" },
      { script: LOG_AT_END },
      { wait: 'body[data-log-at-end]' },
      { wait: '#logs-follow:checked' },
    ],
    expect: [{ selector: '.logs-box' }],
  },
  {
    // Brief 71 LG.24: the same when the filter is cleared.
    name: 'logs-follow-end-filter',
    set: 'session=admin&logs=many&logstream=held',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [
      { fill: '#logs-filter', value: 'offloaded', then: '.logs-status:not(:empty)' },
      // The browser clamps the short list's scroll before it is cleared.
      { sleep: 200 },
      { fill: '#logs-filter', value: '', then: '.log-line >> nth=83' },
      { script: LOG_AT_END },
      { wait: 'body[data-log-at-end]' },
      { wait: '#logs-follow:checked' },
    ],
    expect: [{ selector: '.logs-box' }],
  },
  {
    // Brief 71 LG.24: the same when the window is resized.
    name: 'logs-follow-end-resize',
    set: 'session=admin&logs=many&logstream=held',
    hash: '#/logs/instance/default',
    hold: true,
    opens: [
      { wait: '.log-line' },
      { height: 480 },
      { script: LOG_AT_END },
      { wait: 'body[data-log-at-end]' },
      { wait: '#logs-follow:checked' },
    ],
    expect: [{ selector: '.logs-box' }],
  },
]

// 134 section 5: the traffic window has no shell. Read after each state's own
// markers, which prove the page has loaded.
for (const state of STATES)
  if (state.hash === '#/traffic')
    state.expect.push({ selector: '.banner', absent: true }, { selector: '.nav', absent: true })

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** Runs `fn` under a bound (step 21): when the bound wins, the rejection names
 *  what was waiting and the caller fails that state and moves on. The work
 *  itself cannot be cancelled: it keeps running orphaned, and its late
 *  rejection is swallowed here so it cannot crash the run. */
function withBound(fn, ms, what) {
  const work = (async () => fn())()
  work.catch(() => {})
  let timer
  return Promise.race([
    work,
    new Promise((_, reject) => {
      timer = setTimeout(
        () => reject(new Error(`${what} timed out after ${ms / 1000}s`)),
        ms,
      )
    }),
  ]).finally(() => clearTimeout(timer))
}

/** Records a failing line. The run prints every recorded line, sorted, when it
 *  ends (main's report), whatever ends it, so the output does not depend on
 *  which worker finished first. */
function say(lines, line) {
  lines.push(line)
}

/** The first line of an error message: Playwright's carry a stack. */
const firstLine = (e) => String(e.message ?? e).split('\n')[0]

/** The port the stub printed on its first stdout line. Rejects when the stub
 * exits, errors, prints no port, or stays silent past STUB_START_MS. */
function stubPort(stub) {
  return new Promise((resolve, reject) => {
    let text = ''
    let timer
    const done = (ok, value) => {
      clearTimeout(timer)
      stub.off('exit', onExit)
      stub.off('error', onError)
      stub.stdout.off('data', onData)
      if (ok) resolve(value)
      else reject(new Error(value))
    }
    const onData = (chunk) => {
      text += chunk
      const nl = text.indexOf('\n')
      if (nl < 0) return
      const line = text.slice(0, nl).trim()
      const port = Number(line)
      if (Number.isInteger(port) && port > 0 && port < 65536) done(true, port)
      else done(false, `its first line was "${line}"`)
    }
    const onExit = (code) =>
      done(false, `exited (${code}) before printing a port`)
    const onError = (e) => done(false, `did not start: ${e.message}`)
    timer = setTimeout(
      () => done(false, `printed nothing in ${STUB_START_MS / 1000}s`),
      STUB_START_MS,
    )
    stub.stdout.setEncoding('utf8')
    stub.stdout.on('data', onData)
    stub.on('exit', onExit)
    stub.on('error', onError)
  })
}

/** The state's own marker, on the page, or the reason it is not there. A
 *  marker with a `count` is proven rendered when its Nth element is there: the
 *  list has N. */
async function rendered(page, state) {
  for (const want of state.expect) {
    const loc =
      want.text === undefined
        ? page.locator(want.selector)
        : page.locator(want.selector).filter({ hasText: want.text })
    // `absent: true` (36 NS3b): the marker is not on the page. It is read at
    // once, so it follows the markers that prove the page has loaded.
    if (want.absent === true) {
      if ((await loc.count()) > 0)
        return `present, not wanted: ${want.selector}${want.text === undefined ? '' : ` "${want.text}"`}`
      continue
    }
    const target =
      want.count === undefined ? loc.first() : loc.nth(want.count - 1)
    try {
      await target.waitFor({ timeout: RENDER_MS })
    } catch {
      const what =
        want.text === undefined
          ? want.selector
          : `${want.selector} "${want.text}"`
      const times = want.count === undefined ? '' : ` x${want.count}`
      return `not rendered: ${what}${times}`
    }
  }
  return null
}

/** The state's `menu`: the Menu button, clicked before the markers are read.
 *  Below 960 px the nav is `display: none` until the menu opens (index.css
 *  627), so a state that reads the nav at 320 px has to open it first, and its
 *  markers are the open nav. From 960 px the button is `display: none` (index.css
 *  668) and the nav is the column, so the click is left alone there. A visible
 *  button that never reports `aria-expanded="true"` is a finding, as in
 *  `clicked`. */
async function menuOpened(page, state) {
  if (state.menu !== true) return []
  const loc = page.locator('#menu-button')
  if (!(await loc.isVisible())) return []
  try {
    await loc.click()
    await page
      .locator('#menu-button[aria-expanded="true"]')
      .waitFor({ timeout: RENDER_MS })
  } catch {
    return ['menu: "#menu-button" visible, never aria-expanded="true"']
  }
  return []
}

/** The state's `click` list, in order: a selector is clicked only when it is
 *  visible (the jump toggle is `display: none` from 1280 px, where the list
 *  shows whatever its class) and its `aria-expanded="true"` is then awaited. A
 *  visible control that never opens is a finding; one that is not there at this
 *  width is left alone. */
async function clicked(page, state) {
  const found = []
  for (const sel of state.click ?? []) {
    const loc = page.locator(sel)
    if (!(await loc.isVisible())) continue
    try {
      await loc.click()
      await page.locator(`${sel}[aria-expanded="true"]`).waitFor({
        timeout: RENDER_MS,
      })
    } catch {
      found.push(`click: "${sel}" visible, never aria-expanded="true"`)
    }
  }
  return found
}

/** Whether the control is visible within RENDER_MS (30 N3.9): it is waited for,
 *  not asked once, so a control that comes late is not skipped. */
async function shows(loc) {
  try {
    await loc.waitFor({ state: 'visible', timeout: RENDER_MS })
    return true
  } catch {
    return false
  }
}

/** The state's `open`: one control is clicked and the element its click brings
 *  is awaited. The new-tag pill has no `aria-expanded`, so `click` cannot read
 *  it. A control not visible within RENDER_MS is a finding, unless the state is
 *  `optional` (it hides the control at this width on purpose); one that is
 *  visible and brings nothing is a finding. */
async function opened(page, state) {
  if (state.open === undefined) return []
  const { click, then, force } = state.open
  const loc = page.locator(click)
  if (!(await shows(loc))) {
    return state.optional
      ? []
      : [`open: "${click}" not visible within ${RENDER_MS} ms`]
  }
  try {
    // `force`: a target that looks disabled (aria-disabled) is still clicked;
    // a mouse click also hovers, so a tip can open on the pointer as well.
    await loc.click(force === true ? { force: true } : undefined)
    await page.locator(then).waitFor({ timeout: RENDER_MS })
  } catch {
    return [`open: "${click}" visible, "${then}" never appeared`]
  }
  return []
}

/** The state's `opens`: the steps of it run in order, each `click` one control
 *  clicked and the element its click brings awaited, each `fill` one input
 *  written, each `wait` one element awaited, each `scroll` one element scrolled
 *  to the viewport's top. It is `open` for a chain: the New
 *  model profile form's Hugging Face half needs the opener, the radio, the repo
 *  and Show quants in a row (22 C.10a, the state `model-profiles-new-hf`). A
 *  control not visible within RENDER_MS is a finding (30 N3.9), unless the state
 *  is `optional`, which ends the chain there; one that is visible and brings
 *  nothing is a finding, and the chain stops there. */
async function openedChain(page, state) {
  const found = []
  for (const step of state.opens ?? []) {
    if (step.wait !== undefined) {
      try {
        await page.locator(step.wait).first().waitFor({ timeout: step.timeout ?? RENDER_MS })
      } catch {
        return [`opens: "${step.wait}" never appeared`]
      }
      continue
    }
    // Brief 57 WA.12: `sleep` waits a fixed time, for a check that something
    // late (a 401 in flight) did NOT happen.
    if (step.sleep !== undefined) {
      await page.waitForTimeout(step.sleep)
      continue
    }
    // Brief 129: `height` resizes the viewport (`load` puts it back).
    if (step.height !== undefined) {
      await page.setViewportSize({ width: page.viewportSize().width, height: step.height })
      continue
    }
    if (step.scroll !== undefined) {
      await page.locator(step.scroll).first().evaluate((e) => e.scrollIntoView({ block: 'start' }))
      continue
    }
    // Brief 63 section 5: `forward` moves the state's clock (`clock: true`)
    // on by that many ms, once per poll, each tick waiting for the answer of
    // the polled route `response`, until `until` shows or `max` ticks pass.
    // Playwright's fastForward fires the due timers and moves Date.now with
    // them, so 15 s of polling take well under a second of real time.
    if (step.forward !== undefined) {
      let seen = false
      for (let i = 0; i < (step.max ?? 8) && !seen; i++) {
        try {
          await Promise.all([
            page.waitForResponse(
              (r) => new URL(r.url()).pathname === step.response,
              { timeout: RENDER_MS },
            ),
            page.clock.fastForward(step.forward),
          ])
        } catch {
          return [`opens: no answer of ${step.response} after a ${step.forward} ms tick`]
        }
        try {
          await page.locator(step.until).first().waitFor({ timeout: 500 })
          seen = true
        } catch {
          // Not yet: the next tick.
        }
      }
      if (!seen) return [`opens: "${step.until}" never appeared after ${step.max ?? 8} ticks of ${step.forward} ms`]
      continue
    }
    // Brief 61 GK.8, GK.12: `script` runs a function in the page before the
    // next step (the clipboard taken away, a context made non-secure).
    if (step.script !== undefined) {
      await page.evaluate(step.script)
      continue
    }
    // Brief 51 (CM7h): `gone` is an element an action took away: awaited as
    // detached, the one step that checks an absence after a click.
    if (step.gone !== undefined) {
      try {
        await page.locator(step.gone).first().waitFor({ state: 'detached', timeout: RENDER_MS })
      } catch {
        return [`opens: "${step.gone}" still on the page`]
      }
      continue
    }
    // Brief 99: `select` picks the option whose value is `value` of the select it names.
    if (step.select !== undefined) {
      const sl = page.locator(step.select).first()
      if (!(await shows(sl))) return [`opens: "${step.select}" not visible within ${RENDER_MS} ms`]
      try {
        await sl.selectOption(step.value)
        await page.locator(step.then).first().waitFor({ timeout: RENDER_MS })
      } catch {
        return [`opens: "${step.select}" never showed "${step.then}"`]
      }
      continue
    }
    const sel = step.click ?? step.fill
    const loc = page.locator(sel).first()
    if (!(await shows(loc))) {
      return state.optional
        ? found
        : [`opens: "${sel}" not visible within ${RENDER_MS} ms`]
    }
    try {
      if (step.fill !== undefined) {
        await loc.fill(step.value)
        if (step.then !== undefined)
          await page.locator(step.then).first().waitFor({ timeout: step.timeout ?? RENDER_MS })
      }
      else {
        await loc.click()
        await page.locator(step.then).first().waitFor({ timeout: step.timeout ?? RENDER_MS })
      }
    } catch {
      return [
        `opens: "${sel}" visible, "${step.then ?? step.value}" never used`,
      ]
    }
  }
  return found
}

/** The state's `barMax`: the Save bar is at most that share of the viewport's
 *  height (30 N3.11), read as the page stands; the height is reported in the
 *  finding and in `barHeights` for the report. */
const barHeights = []
async function barTall(page, state) {
  if (state.barMax === undefined) return []
  const bar = page.locator('.save-bar').first()
  if (!(await shows(bar))) return [`bar: not shown`]
  const height = Math.round((await bar.boundingBox())?.height ?? 0)
  barHeights.push(`${state.name}: ${height} px`)
  if (height <= HEIGHT * state.barMax) return []
  return [`bar: ${height} px, over ${state.barMax} of the ${HEIGHT} px viewport`]
}

/** The state's `hover`: the pointer enters `on` and `then` is awaited. The cut
 *  is measured the way 15 section 10 R5 measures it (`scrollWidth >
 *  clientWidth` on the chip's text), because it is the only moment the pill
 *  opens: where the text is whole, opening nothing is what the rule asks, and
 *  that is no finding. The pill stays open for the read that follows. */
async function hovered(page, state) {
  if (state.hover === undefined) return []
  const { on, then } = state.hover
  // `on` names a kind of element the state has several of (the chips of both
  // rows), and strict mode throws on `isVisible` for a selector that matches
  // more than one, so the pointer enters the first: the same chip the cut probe
  // below reads, whose span `querySelector` answers.
  const loc = page.locator(on).first()
  if (!(await loc.isVisible())) return []
  const cut = await page.evaluate((sel) => {
    const span = document.querySelector(`${sel} span`)
    return span !== null && span.scrollWidth > span.clientWidth
  }, on)
  if (!cut) return []
  try {
    // The pill is drawn over its chip (15 section 10 R5), so the open pill
    // covers the target the pointer sits on: the hover is forced, and `then` is
    // the read that says the pill opened.
    await loc.hover({ force: true })
    await page.locator(then).waitFor({ timeout: RENDER_MS })
  } catch {
    return [`hover: "${on}" cut, "${then}" never appeared`]
  }
  return []
}

/** The state's `focus`: the keyboard focus moves to `on` and `then` is awaited.
 *  The reason a − that cannot act shows on focus (22 D4.3) is the moment this
 *  reads: `aria-disabled` keeps the control focusable (22 D4.2), so the keyboard
 *  reaches it and the tip opens. A control that is not visible at this width is
 *  left alone; one that is visible and brings nothing is a finding. */
async function focused(page, state) {
  if (state.focus === undefined) return []
  const { on, then } = state.focus
  const loc = page.locator(on).first()
  if (!(await loc.isVisible())) return []
  try {
    await loc.focus()
    await page.locator(then).waitFor({ timeout: RENDER_MS })
  } catch {
    return [`focus: "${on}" visible, "${then}" never appeared`]
  }
  return []
}

/** The state's `pointer` (brief 92, verb `hover:`): the pointer enters `on`,
 *  and `then` is awaited shown. With `leave`, the pointer then goes to the
 *  corner of the page, and `then` is awaited hidden (the pointer leaving the
 *  box, 92.4). A target that is not there, or a tip that never shows, is a
 *  finding: a missing target never passes. */
async function pointed(page, state) {
  if (state.pointer === undefined) return []
  const { on, then, leave } = state.pointer
  const tip = page.locator(then).first()
  try {
    const loc = page.locator(on).first()
    await loc.waitFor({ timeout: RENDER_MS })
    await loc.hover()
    await tip.waitFor({ timeout: RENDER_MS })
  } catch {
    return [`pointer: "${on}" not there, or "${then}" never shown on hover`]
  }
  if (leave !== true) return []
  try {
    await page.mouse.move(0, 0)
    await tip.waitFor({ state: 'hidden', timeout: RENDER_MS })
  } catch {
    return [`pointer: "${then}" still shown after the pointer left "${on}"`]
  }
  return []
}

/** The state's `keys` (brief 92, the tap's Escape): `then` is awaited shown,
 *  the key is pressed, and `then` is awaited hidden; with `none`, that element
 *  must not be drawn once the tip is shown (no Confirm opens on a tap). A tip
 *  that never shows is a finding, so the hidden wait never passes vacuously.
 *  `closesAt` (92.4a, the user's rule): the width where the key closes the tip,
 *  a tip that covers content (the fallback below the row, 320 px). At any other
 *  width the tip must sit at the end of `beside` (the control), covers nothing,
 *  and the key must keep it once settled. */
async function keyed(page, state, width) {
  if (state.keys === undefined) return []
  const { press, then, none, closesAt } = state.keys
  const tip = page.locator(then).first()
  try {
    await tip.waitFor({ timeout: RENDER_MS })
  } catch {
    return [`keys: "${then}" never shown before ${press}`]
  }
  if (none !== undefined && (await page.locator(none).first().isVisible())) {
    return [`keys: "${none}" is drawn while the tip shows`]
  }
  if (closesAt !== undefined && closesAt !== width) {
    const { beside } = state.keys
    if (beside === undefined) return [`keys: "${then}" names no control to sit beside`]
    // The tip must sit at the end of its control first (`keys.beside`, the
    // control's right edge against the tip's left, 1 px as the row's centre
    // probe reads): a tip that fell back below would prove nothing here.
    const gap = await page.evaluate(
      ([tipSel, controlSel]) => {
        const tip = document.querySelector(tipSel)
        const control = document.querySelector(controlSel)
        if (tip === null || control === null) return null
        return (
          tip.getBoundingClientRect().left -
          control.getBoundingClientRect().right
        )
      },
      ['main .hint-tip', beside],
    )
    if (gap === null || Math.abs(gap) > 1)
      return [`keys: "${then}" is not at the end of its control (92.4a)`]
    await page.keyboard.press(press)
    // Settled before the read: a late close must not pass as kept.
    await sleep(SETTLE_MS)
    return (await tip.isVisible())
      ? []
      : [`keys: "${then}" closed by ${press} where it covers nothing (92.4a)`]
  }
  try {
    await page.keyboard.press(press)
    await tip.waitFor({ state: 'hidden', timeout: RENDER_MS })
  } catch {
    return [`keys: "${then}" still shown after ${press}`]
  }
  return []
}

/** 92.4a: a shown .hint-tip covers no visible text of `main` but its own
 *  control (a button is skipped, the tip's words are the tip's) and no text
 *  of the visually hidden kind. Read as the tip stands at this width; no tip
 *  shown is a finding, so the pin never passes on a state that shows none. */
async function hintTipClear(page, width) {
  // The tip sits at the end of the verb at 1280 px and covers nothing there. At
  // 320 px the row has no room, so the tip falls back below the row over the
  // page's text by design (92.4a); the Escape step of the state then reads that
  // tip closed (`keys.closesAt`), so this probe reads the end placement only.
  if (width !== 1280) return []
  return page.evaluate(() => {
    const tip = document.querySelector('main .hint-tip')
    if (tip === null) return ['hint tip: no tip shown to measure (92.4a)']
    const t = tip.getBoundingClientRect()
    const found = []
    for (const el of document.querySelectorAll('main *')) {
      if (el.closest('.hint-tip') !== null) continue
      if (el.closest('button') !== null) continue
      if (el.closest('.visually-hidden') !== null) continue
      const own = [...el.childNodes].some(
        (n) => n.nodeType === 3 && (n.textContent ?? '').trim() !== '',
      )
      if (!own) continue
      const r = el.getBoundingClientRect()
      if (r.width === 0 || r.height === 0) continue
      if (r.left < t.right && r.right > t.left && r.top < t.bottom && r.bottom > t.top) {
        const words = (el.textContent ?? '').trim().slice(0, 40)
        found.push(`hint tip: covers "${words}" (92.4a)`)
      }
    }
    return found
  })
}

/** 92.8: the run row's verbs share one centre line, every drawn button's centre
 *  within 1 px of the others, at 1280 px (the Remove keeps its place as the last
 *  verb). Below 480 px the row wraps by design, so the verbs take one row step
 *  each and the probe reads the wide layout only. A row that is not there is a
 *  finding. */
async function runVerbsCentre(page, width) {
  if (width !== 1280) return []
  return page.evaluate(() => {
    const row = document.querySelector('main .run-actions')
    if (row === null) return ['run row: no .run-actions on the page (92.8)']
    const centres = [...row.querySelectorAll('button')]
      .filter((b) => b.getClientRects().length > 0)
      .map((b) => {
        const r = b.getBoundingClientRect()
        return r.top + r.height / 2
      })
    if (centres.length < 2) return ['run row: fewer than two verbs drawn (92.8)']
    const spread = Math.max(...centres) - Math.min(...centres)
    return spread > 1
      ? [`run row: the verbs' centre lines differ by ${spread.toFixed(1)} px, over 1 px (92.8)`]
      : []
  })
}

/** The Models list in the narrow layout, read as the page stands below the
 *  480 px fold where the table folds (22 D4.35): the three rules brief 22's IP5
 *  review adds, on the rows the stub lists by the widest instance profile ids
 *  (stub.py `usedby=long`).
 *  - A3 (22 D4.35, kept by IP5.1): the Engine column is folded away, so every
 *    row says what runs it: the name cell's engine line is visible and holds
 *    the words of the Engine column's cell.
 *  - A4 (22 D4.25): the head of a column stands over its column: a header
 *    cell's left and right edges are its body cells' edges, within 1 px.
 *  - A5 (IP5.2, with the D4.37 rule that names the id): a Used by id breaks
 *    only at a break point of its own, a hyphen or a space: no line of an id
 *    starts inside a word. */
async function modelsListNarrow(page, width) {
  if (width > NARROW_MAX) return []
  return page.evaluate(() => {
    const found = []
    const table = document.querySelector('table.model-profiles')
    if (table === null) return ['models list: no table.model-profiles']
    const taken = (el) => {
      const s = getComputedStyle(el)
      const r = el.getBoundingClientRect()
      return s.display === 'none' || r.width < 2 || r.height < 2
    }
    const word = (el) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
    const rows = [...table.querySelectorAll('tbody tr')].filter(
      (tr) => !tr.classList.contains('confirm-row'),
    )
    const cells = (tr) => [...tr.children].filter((c) => c.tagName === 'TD')
    // A3: the engine line of each row (brief 121 MP121.3 as amended: muted text,
    // the Engines chips' words joined by ", ").
    for (const tr of rows) {
      const td = cells(tr)
      const line = td[0]?.querySelector('.muted')
      if (line === null || line === undefined) {
        found.push(`engine line: the name cell of "${word(td[0])}" holds none`)
        continue
      }
      if (taken(line)) {
        found.push(`engine line: not visible in the row "${word(td[0])}"`)
        continue
      }
      const column = td[1]
      const chips = column
        ? [...column.querySelectorAll('ul.chips > li')].map((li) =>
            word(li.querySelector(':scope > span') ?? li),
          )
        : []
      const columnWords = chips.length > 0 ? chips.join(', ') : word(column)
      if (column !== undefined && columnWords !== word(line)) {
        found.push(
          `engine line: "${word(line)}" is not the Engines column "${columnWords}" of the row "${word(td[0])}"`,
        )
      }
    }
    // A4: each head over its column.
    const heads = [...table.querySelectorAll('thead th')]
    heads.forEach((th, n) => {
      if (taken(th)) return
      const head = th.getBoundingClientRect()
      for (const tr of rows) {
        const td = cells(tr)[n]
        if (td === undefined || taken(td)) continue
        const cell = td.getBoundingClientRect()
        if (
          Math.abs(head.left - cell.left) > 1 ||
          Math.abs(head.right - cell.right) > 1
        ) {
          found.push(
            `column ${n + 1} "${word(th)}": head ${Math.round(head.left)}..${Math.round(head.right)}, body cell of the row "${word(cells(tr)[0])}" ${Math.round(cell.left)}..${Math.round(cell.right)}`,
          )
        }
      }
    })
    // A5: each Used by id breaks only at a hyphen or a space.
    for (const tr of rows) {
      const td = cells(tr)[2]
      if (td === undefined) continue
      for (const a of td.querySelectorAll('a')) {
        const text = a.textContent ?? ''
        const node = [...a.childNodes].find((n) => n.nodeType === 3)
        if (node === undefined || text === '') continue
        const tops = []
        for (let i = 0; i < text.length; i++) {
          const r = a.ownerDocument.createRange()
          r.setStart(node, i)
          r.setEnd(node, i + 1)
          tops.push(r.getBoundingClientRect().top)
        }
        for (let i = 1; i < text.length; i++) {
          if (
            tops[i] !== tops[i - 1] &&
            text[i - 1] !== '-' &&
            text[i - 1] !== ' '
          ) {
            found.push(
              `used by: "${text}" breaks inside a word, "${text.slice(i)}" starts a line`,
            )
            break
          }
        }
      }
    }
    return found
  })
}

/** Brief 121 (MP121.1, .2, .3): the Models list's Engines column.
 *  - MP121.1: no header reads "Engine"; the second reads "Engines".
 *  - MP121.2: each chip of an Engines list is a fixed chip (DESIGN 5.2): no
 *    button, the `--surface` fill, a transparent border; a "(not available)"
 *    chip in `--muted`, the others not; at 1280 px a row's chips share one centre
 *    line within 1 px, `--space-2` (8 px) apart.
 *  - The rows the state's `engineRows` names: at 1280 px their Engines chips
 *    read those words, in order (each chip's text is its first span).
 *  - MP121.3 (amended): below the 480 px fold the Engines column is folded
 *    away, the name cell holds no list, and its muted line, visible under the
 *    name link, reads the words joined by ", " ("No engine" for none); every
 *    row's delete button ends inside the table's scroll box. */
async function modelsListEngines(page, width, state) {
  return page.evaluate(([w, want]) => {
    const found = []
    const table = document.querySelector('table.model-profiles')
    if (table === null) return ['engines: no table.model-profiles']
    const word = (el) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
    const heads = [...table.querySelectorAll('thead th')].map(word)
    if (heads.includes('Engine'))
      found.push('engines: a header still reads "Engine" (MP121.1)')
    if (heads[1] !== 'Engines')
      found.push(`engines: the second header reads "${heads[1]}" (MP121.1)`)
    const probe = document.createElement('div')
    probe.style.cssText =
      'position:absolute;visibility:hidden;color:var(--muted);background:var(--surface)'
    document.body.appendChild(probe)
    const mutedColour = getComputedStyle(probe).color
    const surface = getComputedStyle(probe).backgroundColor
    probe.remove()
    const shown = (el) => el.getClientRects().length > 0
    const rows = [...table.querySelectorAll('tbody tr')].filter(
      (tr) => !tr.classList.contains('confirm-row'),
    )
    for (const tr of rows) {
      const tds = [...tr.children].filter((c) => c.tagName === 'TD')
      const name = word(tds[0]?.querySelector('a') ?? tds[0])
      const list = tds[1]?.querySelector('ul.chips')
      const expected = want[name]
      const chipWords = (ul) =>
        ul === null || ul === undefined
          ? []
          : [...ul.querySelectorAll(':scope > li')].map((li) =>
              word(li.querySelector(':scope > span') ?? li),
            )
      if (w === 1280 && expected !== undefined) {
        const got = chipWords(list)
        if (got.join('|') !== expected.join('|'))
          found.push(`engines: the chips of "${name}" read [${got.join(', ')}], not [${expected.join(', ')}] (MP121.2)`)
      }
      if (w <= 480) {
        const line = tds[0]?.querySelector('span.muted')
        const link = tds[0]?.querySelector('a')
        if (tds[0]?.querySelector('ul') !== null && tds[0] !== undefined)
          found.push(`engines: the name cell of "${name}" holds a list at ${w} px, not text (MP121.3)`)
        if (line === null || line === undefined || !shown(line)) {
          found.push(`engines: no visible muted line under the name of "${name}" at ${w} px (MP121.3)`)
        } else {
          if (link && line.getBoundingClientRect().top < link.getBoundingClientRect().bottom - 1)
            found.push(`engines: the line of "${name}" is not under the name at ${w} px (MP121.3)`)
          const words = expected === undefined ? null : expected.length === 0 ? 'No engine' : expected.join(', ')
          if (words !== null && word(line) !== words)
            found.push(`engines: the line under "${name}" reads "${word(line)}", not "${words}" (MP121.3)`)
          if (getComputedStyle(line).color !== mutedColour)
            found.push(`engines: the line under "${name}" is not --muted at ${w} px (MP121.3)`)
        }
        if (list && shown(list) && list.getBoundingClientRect().width > 1)
          found.push(`engines: the Engines column of "${name}" still shows at ${w} px (MP121.3)`)
        const box = table.closest('.table-scroll') ?? table
        const del = tds[tds.length - 1]?.querySelector('button')
        if (del && shown(del) && del.getBoundingClientRect().right > box.getBoundingClientRect().right + 0.5)
          found.push(`engines: the delete of "${name}" ends ${(del.getBoundingClientRect().right - box.getBoundingClientRect().right).toFixed(1)} px past the table's box at ${w} px (MP121.3)`)
      }
      if (list === null || list === undefined) continue
      const chips = [...list.querySelectorAll(':scope > li')]
      for (const li of chips) {
        const s = getComputedStyle(li)
        if (li.querySelector('button') !== null)
          found.push(`engines: a chip of "${name}" holds a button (MP121.2)`)
        if (s.backgroundColor !== surface)
          found.push(`engines: chip "${word(li)}" of "${name}" fill ${s.backgroundColor}, not --surface ${surface} (MP121.2)`)
        if (s.borderTopColor !== 'rgba(0, 0, 0, 0)' && s.borderTopStyle !== 'none')
          found.push(`engines: chip "${word(li)}" of "${name}" border ${s.borderTopColor}, not transparent (MP121.2)`)
        const notThere = word(li).endsWith('(not available)')
        if (notThere !== (s.color === mutedColour))
          found.push(`engines: chip "${word(li)}" of "${name}" colour ${s.color}, ${notThere ? 'not' : 'yet'} --muted (MP121.2)`)
      }
      if (w === 1280 && chips.length > 1) {
        const boxes = chips.map((li) => li.getBoundingClientRect())
        const centres = boxes.map((r) => r.top + r.height / 2)
        if (Math.max(...centres) - Math.min(...centres) > 1)
          found.push(`engines: the chips of "${name}" are not on one line (MP121.2)`)
        for (let i = 1; i < boxes.length; i++) {
          const gap = boxes[i].left - boxes[i - 1].right
          if (Math.abs(gap - 8) > 1)
            found.push(`engines: ${gap.toFixed(1)} px between the chips of "${name}", not --space-2 8 px (MP121.2)`)
        }
      }
    }
    return found
  }, [width, state?.engineRows ?? {}])
}

/** The nav column at the wide widths (brief 26, the IP6a review R1): the
 *  `.layout` grid gives the nav 248 px, so every entry of the Profiles group
 *  keeps its label beside its icon on one line (at the 224 px the sheet had,
 *  "Instance profiles" moved whole under its icon and the pill grew to 64 px
 *  while its siblings stayed 34). Below 960 px the nav is not a column (index.css
 *  784), so the state says nothing there. */
async function navColumn(page, width) {
  if (width < 960) return []
  return page.evaluate(() => {
    const found = []
    const layout = document.querySelector('.layout')
    if (layout === null) return ['nav column: no .layout on the page']
    const column = getComputedStyle(layout).gridTemplateColumns.split(' ')[0]
    if (column !== '248px') {
      found.push(`nav column: ${column} (expected 248px, R1)`)
    }
    const entries = [
      ...document.querySelectorAll('ul[aria-labelledby="nav-profiles"] a'),
    ]
    if (entries.length === 0) {
      return [...found, 'nav column: the Profiles group holds no entry']
    }
    const heights = []
    for (const a of entries) {
      const label = [...a.childNodes].find(
        (n) => n.nodeType === 3 && (n.textContent ?? '').trim() !== '',
      )
      const icon = a.querySelector('.icon')
      if (label === undefined || icon === null) continue
      const range = a.ownerDocument.createRange()
      range.selectNodeContents(label)
      const text = range.getBoundingClientRect()
      const pill = a.getBoundingClientRect()
      heights.push(Math.round(pill.height))
      const words = (label.textContent ?? '').trim()
      // The label is whole on a line of its own when it has no room beside the
      // icon (index.css 588): its box sits under the icon's.
      if (text.top > icon.getBoundingClientRect().bottom) {
        found.push(
          `nav "${words}": the label is under the icon, the pill is ${Math.round(pill.height)} px (R1: one line beside the icon)`,
        )
      }
    }
    const widest = Math.max(...heights)
    const narrowest = Math.min(...heights)
    if (widest - narrowest > 1) {
      found.push(
        `nav entries: heights ${heights.join(' ')} px, the group is not one line each (R1)`,
      )
    }
    return found
  })
}

/** The Instance profiles list in the narrow layout, read as the page stands
 *  below the 480 px fold (brief 26, the IP6a review R2 and R3):
 *  - R2: the Server profile and the Model profiles columns are folded away, so
 *    each row's muted second line under the name carries the server profile
 *    link; the count text of 26.2 sits on its own line below it (89.4), with
 *    no separator. The link takes `--muted`, the line's own colour, so a row
 *    shows one purple link and not two.
 *  - R3: no cell of the table breaks inside a word (the rule D4.37 states for
 *    an id: a line may start after a space or a hyphen, nowhere inside a word),
 *    and a head reads its two words whole.
 *  - R5: the table is no wider than the box it scrolls inside, so the box has
 *    nothing to scroll: a box whose child overflows is a Tab stop in Firefox
 *    and takes a scrollbar, which narrows the box further. */
async function instanceListNarrow(page, width) {
  if (width > NARROW_MAX) return []
  // Brief 89.7: the coder row's muted line counts its entries (its models and
  // its Shadows, the profile entries and SHADOW_PRISTINE of fe/ux/stub.py), not
  // its distinct models.
  const want = S['instance-profiles-configurations-count'].replace('{0}', '4')
  return page.evaluate((want) => {
    const found = []
    const table = document.querySelector('table.instance-profiles')
    if (table === null) {
      return ['instance profiles: no table.instance-profiles']
    }
    // R5: the width the eye has, and the width the table takes. The box's
    // clientWidth is its content less its border and its scrollbar.
    const box = table.parentElement
    if (box === null) {
      found.push('width: the table has no scroll box (R5)')
    } else if (table.scrollWidth > box.clientWidth) {
      found.push(
        `width: the table is ${table.scrollWidth} px, its scroll box ${box.clientWidth} px (R5)`,
      )
    }
    const taken = (el) => {
      const s = getComputedStyle(el)
      const r = el.getBoundingClientRect()
      return s.display === 'none' || r.width < 2 || r.height < 2
    }
    const word = (el) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
    const rows = [...table.querySelectorAll('tbody tr')].filter(
      (tr) => !tr.classList.contains('confirm-row'),
    )
    const cells = (tr) => [...tr.children].filter((c) => c.tagName === 'TD')
    const hidden = (el) => el?.closest('.visually-hidden') !== null
    // R3: every word of a cell ends on the line it starts on.
    const midWord = (el) => {
      const doc = el.ownerDocument
      const walker = doc.createTreeWalker(el, NodeFilter.SHOW_TEXT)
      const out = []
      for (let n = walker.nextNode(); n !== null; n = walker.nextNode()) {
        const text = n.textContent ?? ''
        if (text.trim() === '' || hidden(n.parentElement)) continue
        const tops = []
        for (let i = 0; i < text.length; i++) {
          const r = doc.createRange()
          r.setStart(n, i)
          r.setEnd(n, i + 1)
          tops.push(r.getBoundingClientRect().top)
        }
        for (let i = 1; i < text.length; i++) {
          if (
            tops[i] !== tops[i - 1] &&
            text[i - 1] !== '-' &&
            text[i - 1] !== ' '
          ) {
            out.push(`"${text}" breaks inside a word, "${text.slice(i)}" starts a line`)
            break
          }
        }
      }
      return out
    }
    for (const el of table.querySelectorAll('th, td')) {
      if (taken(el)) continue
      for (const bad of midWord(el)) {
        found.push(`${word(el).slice(0, 24) || 'cell'}: ${bad} (R3)`)
      }
    }
    // R2: the two folded columns speak in the name cell.
    for (const tr of rows) {
      const td = cells(tr)
      const id = word(td[0]?.querySelector('a'))
      const line = td[0]?.querySelector('.muted')
      if (line === null || line === undefined) {
        found.push(`fold: the name cell of "${id}" holds no second line`)
        continue
      }
      if (taken(line)) {
        found.push(`fold: the second line of "${id}" is not visible`)
        continue
      }
      for (const n of [1, 2]) {
        if (td[n] !== undefined && !taken(td[n])) {
          found.push(
            `fold: column ${n + 1} of "${id}" is still laid out (R2 folds it away)`,
          )
        }
      }
      const link = line.querySelector('a')
      if (link === null) {
        found.push(`fold: the second line of "${id}" holds no server profile link`)
        continue
      }
      // 89.4: the server link, then the count on its own line, no separator.
      const count = line.querySelector('.instance-profile-count')
      if (count === null) {
        found.push(`fold: the second line of "${id}" holds no count (89.4)`)
        continue
      }
      const wanted = `${word(link)} ${word(count)}`
      if (word(line) !== wanted) {
        found.push(
          `fold: the second line of "${id}" is "${word(line)}", expected "${wanted}" (R2)`,
        )
      }
      const muted = getComputedStyle(line).color
      const own = getComputedStyle(link).color
      if (own !== muted) {
        found.push(
          `fold: the second line's link of "${id}" is ${own} and the line's words are ${muted} (R2: the link takes --muted)`,
        )
      }
      if (
        id === 'coder' &&
        word(line.querySelector('.instance-profile-count')) !== want
      ) {
        found.push(
          `configurations: the count of "coder" is "${word(count)}", expected "${want}" (89.7)`,
        )
      }
    }
    return found
  }, want)
}

/** The Model profiles section of one instance profile, in the narrow layout
 *  (brief 26, the IP6b review R7, 2026-11-28): the table of 26.7 is the widest
 *  thing on that page, and at 320 px it broke the head "Placement" into
 *  "Placemen t" and the head "Model profile" into "pro file". R7 asks for R3 and
 *  R5's rules on this section:
 *  - nothing in the section breaks inside a word. A line may start after a
 *    space, a hyphen, a dot or an underscore: an id breaks at its own
 *    punctuation (D4.37), nowhere inside a word;
 *  - the table is no wider than the box it scrolls inside, and nothing is wider
 *    than the section, so the box has nothing to scroll and the heads have room
 *    to wrap between words.
 *  The section is read as it stands, so a layout that folds the columns into
 *  stacked rows (what R3 did to the list) passes on the same words. */
async function instanceProfileModelsNarrow(page, width) {
  if (width > NARROW_MAX) return []
  // Below 480 px the model names (first column) may break inside a word (brief 85.12).
  const namesBreak = width < NARROW_MAX
  return page.evaluate((args) => {
    const [title, skipNames] = args
    const found = []
    const head = [...document.querySelectorAll('main h2')].find(
      (h) => (h.textContent ?? '').trim() === title,
    )
    if (head === undefined) {
      return [`models of a profile: no "${title}" heading on the page`]
    }
    const section = head.closest('section')
    if (section === null || section === undefined) {
      return [`models of a profile: "${title}" is not in a section`]
    }
    const taken = (el) => {
      const s = getComputedStyle(el)
      const r = el.getBoundingClientRect()
      return s.display === 'none' || r.width < 2 || r.height < 2
    }
    const word = (el) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
    // R5: the width the eye has, and the width the table takes. The box's
    // clientWidth is its content less its border and its scrollbar.
    const table = section.querySelector('table')
    const nameCells = new Set(
      skipNames && table !== null
        ? [...table.rows].map((row) => row.cells[0]).filter((c) => c !== undefined)
        : [],
    )
    if (table !== null) {
      const box = table.parentElement
      if (box === null) {
        found.push('models of a profile: the table has no scroll box (R5)')
      } else if (table.scrollWidth > box.clientWidth) {
        found.push(
          `models of a profile: the table is ${table.scrollWidth} px, its scroll box ${box.clientWidth} px (R5)`,
        )
      }
    }
    // R5: nothing of the section reaches past the section's own box.
    const room = section.clientWidth
    for (const el of section.querySelectorAll('*')) {
      if (taken(el)) continue
      const w = Math.round(el.getBoundingClientRect().width)
      if (w > room + 1) {
        found.push(
          `models of a profile: a ${el.tagName.toLowerCase()} is ${w} px, the section ${room} px (R5)`,
        )
        break
      }
    }
    const hidden = (el) => el?.closest('.visually-hidden') !== null
    // R7: every word of a visible piece of text ends on the line it starts on.
    // A break after one of these is the id's own (D4.37), so it is allowed: an
    // id keeps breaking at its hyphen, its dot and its underscore.
    const BREAKS = [' ', '-', '.', '_']
    const doc = section.ownerDocument
    const walker = doc.createTreeWalker(section, NodeFilter.SHOW_TEXT)
    for (let n = walker.nextNode(); n !== null; n = walker.nextNode()) {
      const text = n.textContent ?? ''
      const host = n.parentElement
      if (text.trim() === '' || host === null || hidden(host) || taken(host)) {
        continue
      }
      if (nameCells.has(host.closest('th, td'))) continue
      const tops = []
      for (let i = 0; i < text.length; i++) {
        const r = doc.createRange()
        r.setStart(n, i)
        r.setEnd(n, i + 1)
        tops.push(r.getBoundingClientRect().top)
      }
      for (let i = 1; i < text.length; i++) {
        if (tops[i] !== tops[i - 1] && !BREAKS.includes(text[i - 1])) {
          const cell = host.closest('th, td, li, p')
          const rest = text.slice(i)
          found.push(
            `models of a profile: ${word(cell).slice(0, 24) || 'text'}: breaks inside a word, "${rest}" starts a line (R7)`,
          )
          break
        }
      }
    }
    return found
  }, [S['instance-profile-models-title'], namesBreak])
}

// Brief 28 V2f.4 and V2f.3: the Server profiles table at 320 px fits its box
// (no sideways scroll of the box, 1.4.10), and the row's minus is inside the
// box's right edge, so it is in view without a scroll. Measured without the
// text pass: the probes run at the widths of the width pass only.
async function serverListNarrow(page, width) {
  if (width > NARROW_MAX) return []
  return page.evaluate(() => {
    const found = []
    const table = document.querySelector('table.server-profiles')
    if (table === null) {
      return ['server profiles: no table.server-profiles']
    }
    const box = table.parentElement
    if (box === null) {
      found.push('width: the table has no scroll box')
      return found
    }
    if (table.scrollWidth > box.clientWidth) {
      found.push(
        `width: the table is ${table.scrollWidth} px, its scroll box ${box.clientWidth} px (V2f.4)`,
      )
    }
    const edge = box.getBoundingClientRect().right
    for (const button of table.querySelectorAll('tbody td:last-child button')) {
      const r = button.getBoundingClientRect()
      if (r.width > 0 && r.right > edge + 0.5)
        found.push(
          'the row minus: its right edge is past the box, out of view (V2f.3)',
        )
    }
    return found
  })
}

/** 38 B.12a: with 300 files the Browse list scrolls inside the dialog. A mouse
 *  wheel over the list moves its scrollTop, and the point at Choose's centre
 *  still hits Choose: the actions row is never scrolled away or covered. */
async function browseScroll(page) {
  const box = await page.$('dialog[open] .browse-list')
  if (box === null) return ['browse: no .browse-list in the open dialog (38 B.12a)']
  const r = await box.boundingBox()
  if (r === null) return ['browse: the list has no box (38 B.12a)']
  await page.mouse.move(r.x + r.width / 2, r.y + r.height / 2)
  await page.mouse.wheel(0, 600)
  await page
    .waitForFunction(
      () => (document.querySelector('dialog[open] .browse-list')?.scrollTop ?? 0) > 0,
      undefined,
      { timeout: 1500 },
    )
    .catch(() => {})
  return page.evaluate(() => {
    const found = []
    const list = document.querySelector('dialog[open] .browse-list')
    if (list.scrollTop <= 0)
      found.push('browse: a wheel over the list did not scroll it (38 B.12a)')
    const choose = [...document.querySelectorAll('dialog[open] button')].find(
      (b) => b.textContent.trim() === 'Choose',
    )
    if (choose === undefined) return [...found, 'browse: no Choose button']
    const c = choose.getBoundingClientRect()
    const hit = document.elementFromPoint(c.x + c.width / 2, c.y + c.height / 2)
    if (hit === null || !choose.contains(hit))
      found.push('browse: Choose is not what sits at its own centre (38 B.12a)')
    return found
  })
}

/** The instance pills of the open nav (brief 37 NW.5), at every width: the
 *  current link is `coder`'s, its name reads whole beside its icon, every
 *  instance pill is one line (its height within 1 px of 34 px), and
 *  only the 64-character label is cut. */
async function navInstanceLine(page) {
  return page.evaluate(
    ([host, longLabel]) => {
      const found = []
      const current = document.querySelector(
        `${host} a[aria-current="page"]`,
      )
      if (current === null) return ['nav: no current instance link']
      if (current.getAttribute('href') !== '#/instances/coder') {
        found.push(
          `nav: the current link is ${current.getAttribute('href')}, not #/instances/coder`,
        )
      }
      const run = current.querySelector('.nav-instance')
      const icon = current.querySelector('.icon')
      if (run === null || icon === null) {
        return [...found, 'nav: the current link has no icon or no name']
      }
      if ((run.textContent ?? '') !== 'llama.cpp :8580') {
        found.push(`nav: the current name reads "${run.textContent}"`)
      }
      if (run.scrollWidth > run.clientWidth) {
        found.push(
          `nav: the current name is cut (${run.scrollWidth} px in ${run.clientWidth} px, NW.5)`,
        )
      }
      if (run.getBoundingClientRect().top > icon.getBoundingClientRect().bottom) {
        found.push('nav: the current name is under its icon (NW.5)')
      }
      const hostLink = document.querySelector('#nav-host')
      const base = 34
      if (hostLink === null) {
        found.push('nav: no #nav-host link')
      } else {
        const hh = hostLink.getBoundingClientRect().height
        if (Math.abs(hh - base) > 1) {
          found.push(`nav host: the pill is ${Math.round(hh)} px, not 34 (NW.5)`)
        }
        const hs = getComputedStyle(hostLink)
        if (hs.paddingLeft !== '16px' || hs.paddingRight !== '16px') {
          found.push(
            `nav host: padding ${hs.paddingLeft} ${hs.paddingRight}, not 16px (NW.5)`,
          )
        }
      }
      for (const a of document.querySelectorAll(`${host} a[href^="#/instances/"]`)) {
        const span = a.querySelector('.nav-instance')
        const name = span === null ? '' : (span.textContent ?? '')
        const h = a.getBoundingClientRect().height
        const as = getComputedStyle(a)
        if (as.paddingLeft !== '8px' || as.paddingRight !== '8px') {
          found.push(
            `nav "${name}": padding ${as.paddingLeft} ${as.paddingRight}, not 8px (NW.5)`,
          )
        }
        if (Math.abs(h - base) > 1) {
          found.push(
            `nav "${name}": the pill is ${Math.round(h)} px, not 34 (NW.5: one line)`,
          )
        }
        if (span === null) continue
        const cut = span.scrollWidth > span.clientWidth
        if (name === longLabel && !cut) {
          found.push('nav: the 64-character label is not cut (NW.5)')
        }
        if (name !== longLabel && cut) {
          found.push(`nav "${name}": the name is cut (NW.5)`)
        }
      }
      return found
    },
    [NAV_HOST, LONG_LABEL],
  )
}

/** Brief 90, slice 90a (90.2 a, 90.7, 90.8): the switch at rest. The labelled
 *  select shows the profile the instance runs, the button is off, the open
 *  link leads to the profile, and at 320 px the section does not scroll
 *  sideways. */
/** The Server profile section of the instance profile page (90.19): one select
 *  labelled by the server switch label, its selected option by its value, the
 *  button and the Open link by their S keys, no p above the field holding only
 *  a link, and at 320 px no sideways scroll. `want` is the value that must be
 *  selected, `choose` true when the choose option must be the selected one. */
async function serverSectionProbe(page, width, want, opts) {
  return page.evaluate(
    (args) => {
      const [label, button, open, title, narrow, wantValue, choose, chooseText, switched, linkWanted] = args
      const found = []
      const head = [...document.querySelectorAll('main h2')].find(
        (h) => (h.textContent ?? '').trim() === title,
      )
      const section = head?.closest('section')
      if (!section) return ['server profile: no section under its heading']
      const sel = [...section.querySelectorAll('select')].find(
        (s) => (s.labels?.[0]?.textContent ?? '').trim() === label,
      )
      if (!sel) return ['server profile: no select labelled by the server switch label']
      if (wantValue === null) {
        if (sel.value === '') found.push('server profile: the select lost the profile just written')
      } else if (sel.value !== wantValue) {
        found.push(`server profile: the select shows "${sel.value}", not "${wantValue}"`)
      }
      const shown = sel.selectedOptions[0]?.textContent?.trim() ?? ''
      if (choose && shown !== chooseText) found.push(`server profile: the selected option reads "${shown}", not the choose option`)
      const btn = [...section.querySelectorAll('button')].find(
        (b) => (b.textContent ?? '').trim() === button,
      )
      if (!btn || btn.getAttribute('aria-disabled') !== 'true') {
        found.push('server profile: the switch button is not aria-disabled')
      }
      const link = [...section.querySelectorAll('a')].find(
        (a) => (a.textContent ?? '').trim() === open,
      )
      const want = wantValue ?? sel.value
      if (linkWanted && link && link.getAttribute('href') !== '#/profiles/server/' + want) {
        found.push('server profile: the Open link does not lead to the profile in use')
      }
      if (linkWanted && !link) found.push('server profile: no Open link to the profile in use')
      if (!linkWanted && link) found.push('server profile: an Open link is drawn where it must not be (90.19)')
      // 114 S114.5: the link is in the control row, centred on the button's line at 1280 px; the select is 12rem or more.
      if (link && btn) {
        if (link.closest('.field-control') !== sel.closest('.field-control')) found.push('server profile: the Open link is not in the control row (S114.5)')
        const lb = link.getBoundingClientRect()
        const bb = btn.getBoundingClientRect()
        if (!narrow && Math.abs(lb.top + lb.height / 2 - (bb.top + bb.height / 2)) > 1) found.push('server profile: the Open link is not centred on the button (S114.5)')
        if (lb.height < 24) found.push('server profile: the Open link box is under 24 px tall (S114.5)')
      }
      if (sel.getBoundingClientRect().width < 191) found.push(`server profile: the select is ${sel.getBoundingClientRect().width.toFixed(0)} px, under 192 (S114.5)`)
      // 114 S114.7: after a switch the status is inside the field, its left edge the select's.
      if (switched) {
        const status = section.querySelector('[role="status"]')
        const field = sel.closest('.field')
        if (!status || !field || !field.contains(status)) found.push('server profile: the status line is not inside the field (S114.7)')
        else if ((status.textContent ?? '').trim() !== '' && Math.abs(status.getBoundingClientRect().left - sel.getBoundingClientRect().left) > 1) found.push('server profile: the status left edge is not the select\'s (S114.7)')
      }
      const loneLink = [...section.querySelectorAll('p')].some(
        (p) => p.querySelector('a') !== null && p.closest('.field') === null,
      )
      if (loneLink) found.push('server profile: a p above the field holds only a link')
      if (narrow && section.scrollWidth > section.clientWidth) {
        found.push('server profile: the section scrolls sideways at 320 px')
      }
      if (switched && sel.value === '') found.push('server profile: the select lost the profile just written')
      return found
    },
    [
      S['instance-profile-server-switch-label'],
      S['instance-profile-server-switch'],
      S['instance-profile-server-open'],
      S['instance-profile-server-title'],
      width === 320,
      want,
      opts.choose === true,
      S['instance-profile-server-choose'],
      opts.switched === true,
      opts.link === true,
    ],
  )
}

async function instanceProfileServerOpen(page, width) {
  return serverSectionProbe(page, width, 'default', { link: true })
}

async function instanceProfileServerChosen(page) {
  return page.evaluate((open) => {
    const link = [...document.querySelectorAll('main section a')].find((a) => (a.textContent ?? '').trim() === open)
    if (!link) return ['server profile: no Open link after a choice (S114.6)']
    return link.getAttribute('href') === '#/profiles/server/fast' ? [] : [`server profile: the Open link leads to ${link.getAttribute('href')}, not the shown fast (S114.6)`]
  }, S['instance-profile-server-open'])
}

async function instanceProfileServerNone(page, width) {
  return serverSectionProbe(page, width, '', { link: false, choose: true })
}

async function instanceProfileServerSwitchDone(page, width) {
  // The script picks the first other server profile of the pool (default).
  return serverSectionProbe(page, width, null, { link: true, switched: true })
}

async function instanceProfileSwitch(page, width) {
  return page.evaluate(
    (args) => {
      const [label, button, open, title, narrow] = args
      const found = []
      const head = [...document.querySelectorAll('main h2')].find(
        (h) => (h.textContent ?? '').trim() === title,
      )
      const section = head?.closest('section')
      if (!section) return ['instance profile: no section under its heading']
      const sel = [...section.querySelectorAll('select')].find(
        (s) => (s.labels?.[0]?.textContent ?? '').trim() === label,
      )
      if (!sel) return ['instance profile: no select labelled by the switch label']
      const shown = sel.selectedOptions[0]?.textContent?.trim() ?? ''
      if (shown !== 'default') found.push(`instance profile: the select shows "${shown}", not default`)
      const btn = [...section.querySelectorAll('button')].find(
        (b) => (b.textContent ?? '').trim() === button,
      )
      if (!btn || btn.getAttribute('aria-disabled') !== 'true') {
        found.push('instance profile: the switch button is not aria-disabled at rest')
      }
      const link = [...section.querySelectorAll('a')].find(
        (a) => (a.textContent ?? '').trim() === open,
      )
      if (!link || link.getAttribute('href') !== '#/profiles/instance/default') {
        found.push('instance profile: no open link to the profile under the hint')
      }
      const loneLink = [...section.querySelectorAll('p')].some(
        (p) => p.querySelector('a') !== null && p.closest('.field') === null,
      )
      if (loneLink) found.push('instance profile: a p above the field holds only a link')
      // 114 S114.5: the link is in the control row, centred on the button's line at 1280 px; the select is 12rem or more.
      if (link && btn) {
        if (link.closest('.field-control') !== sel.closest('.field-control')) found.push('instance profile: the open link is not in the control row (S114.5)')
        const lb = link.getBoundingClientRect()
        const bb = btn.getBoundingClientRect()
        if (!narrow && Math.abs(lb.top + lb.height / 2 - (bb.top + bb.height / 2)) > 1) found.push('instance profile: the open link is not centred on the button (S114.5)')
        if (lb.height < 24) found.push('instance profile: the open link box is under 24 px tall (S114.5)')
      }
      if (sel.getBoundingClientRect().width < 191) found.push(`instance profile: the select is ${sel.getBoundingClientRect().width.toFixed(0)} px, under 192 (S114.5)`)
      if (narrow && section.scrollWidth > section.clientWidth) {
        found.push('instance profile: the section scrolls sideways at 320 px')
      }
      return found
    },
    [
      S['instance-profile-switch-label'],
      S['instance-profile-switch'],
      S['instance-profile-open'],
      S['instance-profile-title'],
      width === 320,
    ],
  )
}

/** Brief 90, slice 90a (90.5, 90.8): after the switch, the select shows the
 *  profile written, `coder`, and the button is off again. */
async function instanceProfileSwitchDone(page, width) {
  return page.evaluate(
    (args) => {
      const [label, button, title] = args
      const found = []
      const head = [...document.querySelectorAll('main h2')].find(
        (h) => (h.textContent ?? '').trim() === title,
      )
      const section = head?.closest('section')
      if (!section) return ['instance profile: no section under its heading']
      const sel = [...section.querySelectorAll('select')].find(
        (s) => (s.labels?.[0]?.textContent ?? '').trim() === label,
      )
      if (!sel) return ['instance profile: no select after the switch']
      const shown = sel.selectedOptions[0]?.textContent?.trim() ?? ''
      if (shown !== 'coder') found.push(`instance profile: after the switch the select shows "${shown}", not coder`)
      const btn = [...section.querySelectorAll('button')].find(
        (b) => (b.textContent ?? '').trim() === button,
      )
      if (!btn || btn.getAttribute('aria-disabled') !== 'true') {
        found.push('instance profile: the switch button is on after the switch')
      }
      return found
    },
    [S['instance-profile-switch-label'], S['instance-profile-switch'], S['instance-profile-title']],
  )
}

/** Brief 90f (90.29), the several-profile comparison: the select's and the switch button's
 *  boxes of a section, read with the pool of one (the state's) and again with several
 *  profiles (`pool=short`, the page reloaded), then the pool put back. The boxes must be the
 *  same: heights and the button's width (the select's width follows its options and is not
 *  compared). Returns the findings. */
async function switchBoxesMatchSeveral(page, title, label, button, kind) {
  const read = () =>
    page.evaluate(
      ([title, label, button]) => {
        const head = [...document.querySelectorAll('main h2')].find((h) => (h.textContent ?? '').trim() === title)
        const section = head?.closest('section')
        if (!section) return null
        const sel = label === null
          ? section.querySelector('select')
          : [...section.querySelectorAll('select')].find((x) => (x.labels?.[0]?.textContent ?? '').trim() === label)
        const btn = [...section.querySelectorAll('button')].find((b) => (b.textContent ?? '').trim() === button)
        if (!sel || !btn) return null
        const s = sel.getBoundingClientRect()
        const b = btn.getBoundingClientRect()
        return { options: sel.options.length, selHeight: s.height, btnHeight: b.height, btnWidth: b.width }
      },
      [title, label, button],
    )
  const reload = async (pool) => {
    await page.evaluate(async (v) => {
      await fetch(`/__set?pool=${v}`)
    }, pool)
    await page.reload()
    await page.waitForSelector('main section select')
  }
  const one = await read()
  let several = null
  try {
    await reload('short')
    several = await read()
  } finally {
    await reload('one')
  }
  if (one === null || several === null) return [`${kind}: the select and the button could not be measured with one and several profiles`]
  const found = []
  if (one.options !== 1) found.push(`${kind}: the select holds ${one.options} options before the flip, wanted 1`)
  if (several.options <= 1) found.push(`${kind}: the select holds ${several.options} options after the flip, wanted more than 1 (the reload kept the old data)`)
  for (const key of ['selHeight', 'btnHeight', 'btnWidth']) {
    if (Math.abs(one[key] - several[key]) > 1) {
      found.push(`${kind}: ${key} is ${one[key].toFixed(1)} px with one profile, ${several[key].toFixed(1)} px with several (90.29)`)
    }
  }
  return found
}

/** Brief 90f (90.22, 90.29): the instance page's section with a pool of one. The
 *  select holds the one profile the instance runs, alone; the button is
 *  aria-disabled; the select and the button have the boxes they have with several
 *  profiles; the section does not scroll sideways at 320 px. */
async function instanceProfileSwitchOne(page, width) {
  const found = await page.evaluate(
    (args) => {
      const [label, button, open, title, narrow] = args
      const found = []
      const head = [...document.querySelectorAll('main h2')].find(
        (h) => (h.textContent ?? '').trim() === title,
      )
      const section = head?.closest('section')
      if (!section) return ['instance profile one: no section under its heading']
      const sel = [...section.querySelectorAll('select')].find(
        (s) => (s.labels?.[0]?.textContent ?? '').trim() === label,
      )
      if (!sel) return ['instance profile one: no select labelled by the switch label']
      if (sel.options.length !== 1) found.push(`instance profile one: the select holds ${sel.options.length} options, not one`)
      const shown = sel.selectedOptions[0]?.textContent?.trim() ?? ''
      if (shown !== 'default') found.push(`instance profile one: the select shows "${shown}", not default`)
      const btn = [...section.querySelectorAll('button')].find(
        (b) => (b.textContent ?? '').trim() === button,
      )
      if (!btn || btn.getAttribute('aria-disabled') !== 'true') {
        found.push('instance profile one: the switch button is not aria-disabled')
      }
      const link = [...section.querySelectorAll('a')].find(
        (a) => (a.textContent ?? '').trim() === open,
      )
      if (!link || link.getAttribute('href') !== '#/profiles/instance/default') {
        found.push('instance profile one: no open link to the profile under the hint')
      }
      const loneLink = [...section.querySelectorAll('p')].some(
        (p) => p.querySelector('a') !== null && p.closest('.field') === null,
      )
      if (loneLink) found.push('instance profile one: a p above the field holds only a link')
      if (narrow && section.scrollWidth > section.clientWidth) {
        found.push('instance profile one: the section scrolls sideways at 320 px')
      }
      return found
    },
    [
      S['instance-profile-switch-label'],
      S['instance-profile-switch'],
      S['instance-profile-open'],
      S['instance-profile-title'],
      width === 320,
    ],
  )
  return [
    ...found,
    ...(await switchBoxesMatchSeveral(page, S['instance-profile-title'], S['instance-profile-switch-label'], S['instance-profile-switch'], 'instance profile one')),
  ]
}

/** Brief 90f (90.22, 90.29): the Server profile section with a pool of one: the
 *  server profile in use, alone in the select, the button off, the Open link
 *  drawn, the select and the button as high and wide as with several profiles. */
async function instanceProfileServerOne(page, width) {
  const found = await serverSectionProbe(page, width, 'default', { link: true })
  const options = await page.evaluate((title) => {
    const head = [...document.querySelectorAll('main h2')].find(
      (h) => (h.textContent ?? '').trim() === title,
    )
    const section = head?.closest('section')
    const sel = section?.querySelector('select')
    const out = []
    if (sel && sel.options.length !== 1) out.push(`server profile one: the select holds ${sel.options.length} options, not one`)
    return out
  }, S['instance-profile-server-title'])
  return [
    ...found,
    ...options,
    ...(await switchBoxesMatchSeveral(page, S['instance-profile-server-title'], null, S['instance-profile-server-switch'], 'server profile one')),
  ]
}

// 134 LT134.8: at 320 px the strip's icon stands on the row of the first line of
// its text, not alone above it.
/** Brief 136 section 6 and 138's design review: the frames in two columns at
 *  1280 px; there, with four one-line names, rows 72 px at most and System's
 *  heading by 920 px, idle and busy; two frames side by side at 320 px; then
 *  every row turns busy on the state's clock, and no row, frame or System may
 *  move. */
async function speedsRows(page, width) {
  const measure = () => page.evaluate((title) => {
    const rect = (e) => {
      const r = e.getBoundingClientRect()
      return { left: r.left, right: r.right, top: r.top + window.scrollY, height: r.height }
    }
    // What stands under Speeds: System's heading must not move.
    const tree = [...document.querySelectorAll('main h2')].find((h) => h.textContent === title) ?? null
    return {
      tree: tree === null ? null : rect(tree),
      rows: [...document.querySelectorAll('main li.speed')].map((li) => {
        const name = li.querySelector('.speed-name')
        return {
          ...rect(li),
          oneLine: name !== null && name.getBoundingClientRect().height < 1.8 * (parseFloat(getComputedStyle(name).lineHeight) || 24),
          frames: [...li.querySelectorAll('svg.metric-plot')].map(rect),
        }
      }),
    }
  }, S['node-usage-title'])
  const found = []
  const room = ({ rows, tree }, when) => {
    if (width < 1280 || rows.length !== 4 || !rows.every((r) => r.oneLine)) return
    for (const r of rows)
      if (r.height > 72) found.push(`speeds: a ${when} row is ${Math.round(r.height)} px high, not 72 at most (138 design review)`)
    if (tree === null || tree.top > 920)
      found.push(`speeds: System's heading starts at ${Math.round(tree?.top ?? -1)} px ${when}, not by 920 (138 design review)`)
  }
  const before = await measure()
  if (before.rows.length === 0) return ['speeds: no li.speed (136 LT136.2)']
  if (before.rows.some((r) => r.frames.length !== 2)) return ['speeds: a row without its two frames (136 LT136.3)']
  if (width >= 1280) {
    for (const [i, what] of [[0, 'Prefill'], [1, 'Generation']]) {
      for (const side of ['left', 'right']) {
        const at = before.rows.map((r) => r.frames[i][side])
        if (Math.max(...at) - Math.min(...at) > 1)
          found.push(`speeds: the ${what} frames' ${side} edges differ by ${Math.round(Math.max(...at) - Math.min(...at))} px (136 section 6)`)
      }
    }
  }
  room(before, 'idle')
  if (width === 320)
    for (const { frames: [a, b] } of before.rows)
      if (Math.abs(a.top - b.top) > 1 || b.left < a.right)
        found.push('speeds: the two frames are not side by side with level tops at 320 px (136 LT136.12)')
  const res = await page.evaluate(() => fetch('/__set?speeds=busy').then((r) => r.ok))
  if (!res) return [...found, 'speeds: the set request failed']
  try {
    await Promise.all([
      page.waitForResponse((r) => new URL(r.url()).pathname === '/api/gateway/speeds', { timeout: RENDER_MS }),
      page.clock.fastForward(5000),
    ])
    // The second row is silent until the busy answer is drawn.
    await page.locator('main li.speed strong >> nth=7').waitFor({ timeout: RENDER_MS })
  } catch {
    return [...found, 'speeds: the busy answer never drew 8 figures (136 LT136.5, LT136.10)']
  }
  const after = await measure()
  room(after, 'busy')
  const moved = (a, b) => Math.abs(a.top - b.top) > 1 || Math.abs(a.height - b.height) > 1
  before.rows.forEach((r, i) => {
    const now = after.rows[i]
    if (now === undefined || moved(r, now))
      found.push(`speeds: row ${i + 1} is ${Math.round(r.height)} px idle, ${Math.round(now?.height ?? 0)} px busy, or moved (136 LT136.10)`)
    else if (r.frames.some((f, n) => moved(f, now.frames[n]) || Math.abs(f.left - now.frames[n].left) > 1))
      found.push(`speeds: a frame of row ${i + 1} moved when a point arrived (136 LT136.10)`)
  })
  if (before.tree !== null && after.tree !== null && Math.abs(before.tree.top - after.tree.top) > 1)
    found.push('speeds: System moved when a point arrived (136 LT136.10)')
  return found
}

/** 138's design review (SP138.19): the first answer of an instance page's
 *  speeds moves Tags, what stands under the section, by 8 px at most. The page
 *  is loaded again with that answer held. */
async function speedsArrival(page) {
  const url = (u) => u.pathname === '/api/gateway/speeds'
  let release
  const held = new Promise((resolve) => (release = resolve))
  const hold = async (route) => {
    await held
    await route.fallback()
  }
  const top = () =>
    page.evaluate(() => {
      const under = document.querySelector('main .gateway-speeds')?.nextElementSibling
      return under ? under.getBoundingClientRect().top + window.scrollY : null
    })
  await page.route(url, hold)
  try {
    await page.reload()
    await page.locator('main .gateway-speeds + *').waitFor({ timeout: RENDER_MS })
    // The rest of the page is drawn: only the section still holds a skeleton.
    await page.locator('main .skeleton:not(.gateway-speeds .skeleton)').first().waitFor({ state: 'detached', timeout: RENDER_MS })
    const before = await top()
    release()
    await page.locator('main li.speed path.node-history-avg >> nth=0').waitFor({ timeout: RENDER_MS })
    const after = await top()
    return Math.abs(after - before) > 8
      ? [`speeds-arrival: Tags moved ${Math.round(after - before)} px at the first answer, 8 at most (138 SP138.19)`]
      : []
  } finally {
    release()
    await page.unroute(url, hold)
  }
}

async function stripIconRow(page, width) {
  if (width > NARROW_MAX) return []
  return page.evaluate((w) => {
    const icon = document.querySelector('.logs-strip svg')
    const note = document.querySelector('#gateway-traffic-note')
    const text = [...(note?.childNodes ?? [])].find((n) => n.nodeType === Node.TEXT_NODE && n.textContent.trim() !== '')
    if (icon === null || text === undefined) return [`strip-icon-row: no icon or no text in the strip at ${w} px (134 LT134.8)`]
    const range = document.createRange()
    range.selectNodeContents(text)
    const line = range.getClientRects()[0]
    const box = icon.getBoundingClientRect()
    const middle = box.top + box.height / 2
    return middle < line.top || middle > line.bottom
      ? [`strip-icon-row: the icon's middle is at ${Math.round(middle)} px, the text's first line at ${Math.round(line.top)} to ${Math.round(line.bottom)}, at ${w} px (134 LT134.8)`]
      : []
  }, width)
}

/** The probes, by the name a state's `probe` gives. */
/** 38 S.12 (amended in the 38S review): the Search results' rows. The list never
 *  scrolls sideways (an id with no break point breaks), every chevron is inside
 *  its button and centred on the id's first line within 1 px, the rows are at
 *  least 40 px high, no pill (the card radius), 8 px apart; at 1024 px and wider
 *  step 1's query, sort and Search sit in one row, bottoms within 1 px. */
async function searchRows(page, width) {
  return page.evaluate((w) => {
    const found = []
    const d = document.querySelector('dialog[open]')
    if (d === null) return ['search: no open dialog (38 S.12)']
    const list = d.querySelector('.browse-list')
    if (list === null) return ['search: no .browse-list (38 S.12)']
    if (list.scrollWidth !== list.clientWidth)
      found.push(
        `search: the list scrolls sideways, ${list.scrollWidth} of ${list.clientWidth} px (38 S.12)`,
      )
    const probe = document.createElement('div')
    probe.style.borderRadius = 'var(--radius-card)'
    d.appendChild(probe)
    const card = getComputedStyle(probe).borderRadius
    probe.remove()
    const rows = [...list.querySelectorAll('ul button')]
    if (rows.length < 3) found.push(`search: ${rows.length} result rows, wanted 3 or more`)
    rows.forEach((b, i) => {
      const r = b.getBoundingClientRect()
      const name = b.querySelector('.mono')?.textContent ?? `row ${i}`
      if (r.height < 39.5) found.push(`search: ${name} is ${r.height} px high, under 40 (38 S.12)`)
      if (getComputedStyle(b).borderRadius !== card)
        found.push(`search: ${name} is a pill, not the card radius (38 S.12)`)
      const icon = b.querySelector(':scope > .icon')
      if (icon === null) return found.push(`search: ${name} has no chevron`)
      const ir = icon.getBoundingClientRect()
      if (ir.left < r.left - 0.5 || ir.right > r.right + 0.5)
        found.push(`search: the chevron of ${name} is outside its button (38 S.12)`)
      const id = b.querySelector('.mono')
      const range = document.createRange()
      range.selectNodeContents(id)
      const first = range.getClientRects()[0]
      const dy = Math.abs(ir.top + ir.height / 2 - (first.top + first.height / 2))
      if (dy > 1)
        found.push(`search: the chevron of ${name} is ${dy.toFixed(1)} px off the id's first line (38 S.12)`)
      if (i > 0) {
        const gap = r.top - rows[i - 1].getBoundingClientRect().bottom
        if (Math.abs(gap - 8) > 1) found.push(`search: ${name} is ${gap.toFixed(1)} px under the row above, wanted 8 (38 S.12)`)
      }
    })
    if (w >= 1024) {
      const q = d.querySelector('input[type="search"]')
      const sel = d.querySelector('select')
      const go = d.querySelector('form[role="search"] button[type="submit"]')
      if (q && sel && go) {
        const [a, b, c] = [q, sel, go].map((e) => e.getBoundingClientRect())
        if (Math.abs(a.bottom - b.bottom) > 1 || Math.abs(a.bottom - c.bottom) > 1)
          found.push(`search: query, sort and Search are not on one bottom line (${a.bottom}, ${b.bottom}, ${c.bottom}) (38 S.12 advice)`)
        if (!(a.right <= b.left + 0.5 && b.right <= c.left + 0.5))
          found.push('search: query, sort and Search are not in one row at 1280 px (38 S.12 advice)')
      } else found.push('search: step 1 controls missing')
    }
    return found
  }, width)
}

/** 38 F.11 (made exact in the 38F review): from the last visible line of one
 *  picker (its kept line, last button or quant list) to the next picker's
 *  legend text, and from the draft picker's last line to the Project URL term,
 *  is 24 px (--space-5) within 1 px. Pairs: Model to MMProj, MMProj to Draft
 *  model, Draft model to Project URL. Element boxes, not text runs (whose
 *  half-leading is not the gap): the bottom of the last visible p, label,
 *  input, button or select after one legend, to the top of the next legend's
 *  `.field-label` box or of the Project URL term. */
async function pickerSpacing(page, width) {
  return page.evaluate(
    ([w, modelLabel, projectUrl]) => {
      const body = document.getElementById('model-profile-assets-body')
      if (!body) return ['picker spacing: no Assets body (38 F.11)']
      const legend = (text) =>
        [...body.querySelectorAll('legend')].find((l) => l.textContent.trim() === text)
      const term = [...body.querySelectorAll('dt')].find((d) => d.textContent.trim() === projectUrl)
      // 49.1: the Model file field has no legend; its combobox's label starts it.
      const modelField = [...body.querySelectorAll('[role="combobox"]')]
        .find((c) => c.labels?.[0]?.textContent.includes(modelLabel))?.labels[0]
      // 103.11: the Per-layer table field, its label's `.field-label` wrapper gives the top.
      const pleLabel = body.querySelector('label[for="model-profile-ple-control"]')?.closest('.field-label')
      const starts = [
        ['Model file', modelField],
        ['MMProj', legend('MMProj')],
        ['Draft model', legend('Draft model')],
        ['Per-layer table', pleLabel],
        ['Project URL', term],
      ]
      const missing = starts.filter(([, el]) => !el).map(([n]) => n)
      if (missing.length) return [`picker spacing: missing ${missing.join(', ')} (38 F.11)`]
      const top = (el) => (el.querySelector('.field-label') ?? el).getBoundingClientRect().top
      const visible = (el) => {
        const r = el.getBoundingClientRect()
        return r.height > 0 && r.width > 0 && getComputedStyle(el).visibility !== 'hidden'
      }
      const found = []
      for (let i = 0; i < starts.length - 1; i++) {
        const [name, from] = starts[i]
        const [next, to] = starts[i + 1]
        let bottom = -Infinity
        for (const n of body.querySelectorAll('p, label, input, button, select, textarea')) {
          const after = from.compareDocumentPosition(n) & Node.DOCUMENT_POSITION_FOLLOWING
          const before = n.compareDocumentPosition(to) & Node.DOCUMENT_POSITION_FOLLOWING
          if (!after || !before || to.contains(n) || !visible(n)) continue
          bottom = Math.max(bottom, n.getBoundingClientRect().bottom)
        }
        if (bottom === -Infinity) {
          found.push(`picker spacing: no visible line under ${name} (38 F.11)`)
          continue
        }
        const gap = top(to) - bottom
        if (Math.abs(gap - 24) > 1)
          found.push(`picker spacing: ${gap.toFixed(1)} px from the last line of ${name} to ${next}, wanted 24 at ${w} px (38 F.11)`)
      }
      return found
    },
    [width, S['model-profile-model-file'], S['model-profile-project-url']],
  )
}

/** 39 DL1.3 to DL1.5 as brief 49 keeps them (CM7e, section 3), element boxes
 *  only: the draft picker's bar beside the whole picker, its two choices one per
 *  line at one left, 8 px apart, and at 1280 px the MMProj and Draft model
 *  legends centred on their first choice. The Model file field has no legend and
 *  no radio group (49.1): its box is found by its combobox's label. */
async function pickerGeometry(page, width) {
  return page.evaluate(
    ([w, mmLegend, draftLegend, modelLabel]) => {
      const found = []
      const body = document.getElementById('model-profile-assets-body')
      if (!body) return ['picker geometry: no Assets body (39 DL1)']
      const legend = (text) =>
        [...body.querySelectorAll('legend')].find((l) => l.textContent.trim() === text)?.querySelector('.field-label')
      const named = { MMProj: legend(mmLegend), 'Draft model': legend(draftLegend) }
      const missing = Object.keys(named).filter((n) => !named[n])
      if (missing.length) return [`picker geometry: missing the legend of ${missing.join(', ')} (39 DL1)`]
      const visible = (el) => {
        const r = el.getBoundingClientRect()
        return r.height > 0 && r.width > 0 && getComputedStyle(el).visibility !== 'hidden'
      }
      const rect = (el) => el.getBoundingClientRect()
      const centre = (r) => r.top + r.height / 2
      const space3 = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--space-3'))
      const pickerOf = (name) => named[name].closest('.source-picker')
      const choicesOf = (picker) => [...picker.querySelectorAll(':scope > fieldset:not(.hf-quants) > .field-control > label')]

      // 49.1: the Model file box, found by the label of its combobox.
      const modelBox = [...body.querySelectorAll('[role="combobox"]')]
        .find((c) => c.labels?.[0]?.textContent.includes(modelLabel))
        ?.closest('.source-picker')
      if (!modelBox) found.push('picker geometry: no Model file box (49.1)')

      // DL1.3: the draft's bar beside the whole picker.
      const draft = pickerOf('Draft model')
      if (!draft) found.push('picker geometry: the draft picker is in no div.source-picker (39 DL1.2)')
      else if (!draft.classList.contains('changed')) found.push(`picker geometry: the draft picker is not marked changed at ${w} px (39 DL1.2)`)
      else {
        const cs = getComputedStyle(draft, '::before')
        const r = rect(draft)
        const barTop = r.top + parseFloat(cs.top)
        const barBottom = r.bottom - parseFloat(cs.bottom)
        const barLeft = r.left + parseFloat(cs.left)
        const legendTop = rect(named['Draft model']).top
        if (Math.abs(barTop - legendTop) > 1)
          found.push(`picker geometry: the draft bar starts at ${barTop.toFixed(1)}, its legend at ${legendTop.toFixed(1)}, at ${w} px (39 DL1.3)`)
        let low = -Infinity
        for (const n of draft.querySelectorAll('input[type="text"], button, p, label, .field-control')) if (visible(n)) low = Math.max(low, rect(n).bottom)
        if (low === -Infinity) found.push(`picker geometry: no visible line in the draft picker at ${w} px (39 DL1.3)`)
        else if (Math.abs(barBottom - low) > 1)
          found.push(`picker geometry: the draft bar ends at ${barBottom.toFixed(1)}, its lowest line at ${low.toFixed(1)}, at ${w} px (39 DL1.3)`)
        const want = r.left - space3
        if (Math.abs(barLeft - want) > 1)
          found.push(`picker geometry: the draft bar starts at x ${barLeft.toFixed(1)}, wanted ${want.toFixed(1)} at ${w} px (39 DL1.3)`)
      }

      // 49 D2 (brief 49 designer review D2): a two-choice group keeps its row, so
      // at 1280 px the two choices of each group share one top within 1 px. This
      // replaces the 8 px stack of 39 DL1.4 for the draft's group.
      if (w === 1280) {
        for (const name of ['MMProj', 'Draft model']) {
          const two = choicesOf(pickerOf(name))
          if (two.length !== 2) found.push(`picker geometry: ${name} has ${two.length} choices, wanted 2 (49 D2)`)
          else if (Math.abs(rect(two[0]).top - rect(two[1]).top) > 1)
            found.push(`picker geometry: the ${name} choices start at tops ${rect(two[0]).top.toFixed(1)} and ${rect(two[1]).top.toFixed(1)}, wanted one row at ${w} px (49 D2)`)
        }
      }
      if (w === 1280) {
        // DL1.5: the legend centred on its first choice.
        for (const name of ['MMProj', 'Draft model']) {
          const first = choicesOf(pickerOf(name))[0]
          if (!first) { found.push(`picker geometry: no first choice in ${name} (39 DL1.5)`); continue }
          const gap = Math.abs(centre(rect(named[name])) - centre(rect(first)))
          if (gap > 1) found.push(`picker geometry: the ${name} legend centre is ${gap.toFixed(1)} px off its first choice at 1280 px (39 DL1.5)`)
        }
        // DL1.5: the MMProj choice row 40 px high.
        const row = pickerOf('MMProj').querySelector(':scope > fieldset:not(.hf-quants) > .field-control')
        if (!row) found.push('picker geometry: no choice row in MMProj (39 DL1.5)')
        else if (Math.abs(rect(row).height - 40) > 1) found.push(`picker geometry: the MMProj choice row is ${rect(row).height.toFixed(1)} px high, wanted 40 at 1280 px (39 DL1.5)`)
      }
      return found
    },
    [width, 'MMProj', S['model-profile-draft-model'], S['model-profile-model-file']],
  )
}

/** 38 S.12 (opener row): Show quants and Search Hugging Face share one wrapping
 *  flex row; at every width they are one row 8 px apart (tops within 1 px) or
 *  wrapped with 8 px between them. Search Hugging Face centres its icon with an
 *  8 px gap (a flex item's display is blockified, so display is not checked). */
async function searchOpener(page, width) {
  return page.evaluate(
    ([w, showText, openText]) => {
      const all = [...document.querySelectorAll('main button')]
      const show = all.find((b) => b.textContent.trim() === showText)
      const open = all.find((b) => b.textContent.trim().startsWith(openText))
      if (!show || !open) return ['search opener: Show quants or Search Hugging Face is missing']
      const found = []
      if (show.parentElement !== open.parentElement)
        return ['search opener: the two buttons are not in one row element (38 S.12)']
      const row = getComputedStyle(show.parentElement)
      if (row.display !== 'flex' || row.flexWrap !== 'wrap')
        found.push(`search opener: the row is ${row.display} ${row.flexWrap}, wanted a wrapping flex (38 S.12)`)
      if (row.columnGap !== '8px' || row.rowGap !== '8px')
        found.push(`search opener: the row gap is ${row.rowGap} ${row.columnGap}, wanted 8px (38 S.12)`)
      const ob = getComputedStyle(open)
      if (ob.alignItems !== 'center')
        found.push(`search opener: Search Hugging Face aligns its items ${ob.alignItems}, wanted center (38 S.12)`)
      if (ob.columnGap !== '8px')
        found.push('search opener: the icon gap of Search Hugging Face is not 8px (38 S.12)')
      // One rule at every width: one row 8 px apart, or wrapped 8 px under.
      const a = show.getBoundingClientRect()
      const b = open.getBoundingClientRect()
      if (Math.abs(a.top - b.top) <= 1) {
        if (Math.abs(b.left - a.right - 8) > 1)
          found.push(`search opener: in one row the horizontal gap is ${(b.left - a.right).toFixed(1)} px, wanted 8 (38 S.12)`)
      } else if (Math.abs(b.top - a.bottom - 8) > 1) {
        found.push(`search opener: wrapped, the vertical gap is ${(b.top - a.bottom).toFixed(1)} px, wanted 8 (38 S.12)`)
      }
      return found
    },
    [width, S['hf-show-quants'], S['hf-search-open'] ?? 'Search Hugging Face'],
  )
}

/** 38 S.13, in the 200 % text pass (also Browse): the open dialog does not
 *  scroll sideways, the list box is at least min(12rem, 40dvh) high, and the
 *  third result, when there is a result list, takes a click. */
async function dialogText(page) {
  return page.evaluate(() => {
    const found = []
    const d = document.querySelector('dialog[open]')
    if (d === null) return ['dialog text: no open dialog (38 S.13)']
    if (d.scrollWidth !== d.clientWidth)
      found.push(`dialog text: the dialog scrolls sideways, ${d.scrollWidth} of ${d.clientWidth} px (38 S.13)`)
    const list = d.querySelector('.browse-list')
    if (list === null) return [...found, 'dialog text: no .browse-list (38 S.13)']
    const probe = document.createElement('div')
    probe.style.cssText = 'height: min(12rem, 40dvh); position: absolute; visibility: hidden'
    d.appendChild(probe)
    const floor = probe.getBoundingClientRect().height
    probe.remove()
    const h = list.getBoundingClientRect().height
    if (h < floor - 1)
      found.push(`dialog text: the list is ${h.toFixed(0)} px high, under min(12rem, 40dvh) = ${floor.toFixed(0)} (38 S.13)`)
    const third = list.querySelectorAll('ul button')[2]
    if (third !== undefined) {
      third.scrollIntoView({ block: 'center' })
      const r = third.getBoundingClientRect()
      const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)
      if (hit === null || !third.contains(hit))
        found.push('dialog text: the third result is covered, not clickable (38 S.13)')
    }
    return found
  })
}

/** 38 F.5 (38F review D1): in the field's quant list the disabled quant's text
 *  starts at the other quants' text x within 1 px, on one line, and its reason
 *  starts on the next line at that x. */
async function draftQuants(page, width) {
  return page.evaluate((w) => {
    const list = document.querySelector('main .hf-quants:has(input[type="radio"]:disabled)')
    if (!list) return ['draft quants: no quant list with a disabled quant (38 F.5)']
    const labels = [...list.querySelectorAll('label')]
    const off = labels.find((l) => l.querySelector('input:disabled'))
    const on = labels.find((l) => l.querySelector('input:enabled'))
    if (!off || !on) return ['draft quants: no enabled or no disabled quant (38 F.5)']
    const textOf = (l) => l.querySelector(':scope > span > span')
    const text = textOf(off)
    const reason = off.querySelector(':scope > span > span + span')
    const other = textOf(on)
    if (!text || !reason || !other) return ['draft quants: the quant text or its reason is not in one wrapper span (38 F.5)']
    const found = []
    const x = other.getClientRects()[0].left
    const lines = text.getClientRects()
    if (lines.length === 0) return ['draft quants: the disabled quant\'s text is not drawn (38 F.5)']
    if (lines.length !== 1)
      found.push(`draft quants: the disabled quant's text takes ${lines.length} lines at ${w} px, wanted 1 (38 F.5)`)
    const t = lines[0]
    if (Math.abs(t.left - x) > 1)
      found.push(`draft quants: the disabled quant's text starts at ${t.left.toFixed(1)}, the others at ${x.toFixed(1)}, at ${w} px (38 F.5)`)
    const r = reason.getClientRects()[0]
    if (r.top < t.bottom - 0.5)
      found.push(`draft quants: the reason is not on the line under the quant text at ${w} px (38 F.5)`)
    if (Math.abs(r.left - x) > 1)
      found.push(`draft quants: the reason starts at ${r.left.toFixed(1)}, the quant text at ${x.toFixed(1)}, at ${w} px (38 F.5)`)
    return found
  }, width)
}

/** 36 NS3b.10: every Notice that follows a value list starts 12 px (--space-3,
 *  within 1 px) below the list's box. 65 NS6c.12: a Notice inside a saving
 *  section's field sits on the field's grid, so it starts the field's own row
 *  gap (within 1 px) below the item above it, the notice carrying no block
 *  margin of its own. Element boxes, not Range rects: the bottom of the list
 *  (or of the item above), the top of the notice's own box. */
async function noticeSpacing(page) {
  return page.evaluate(() => {
    const found = []
    // A hidden sibling (a closed About hint) draws no box to measure from.
    const shown = (e, step) => {
      while (e !== null && !e.checkVisibility()) e = e[step]
      return e
    }
    for (const notice of document.querySelectorAll('main .notice')) {
      const prev = shown(notice.previousElementSibling, 'previousElementSibling')
      if (!prev) continue
      const field = notice.closest('fieldset.field')
      if (field !== null) {
        const gap = notice.getBoundingClientRect().top - prev.getBoundingClientRect().bottom
        const rowGap = parseFloat(getComputedStyle(field).rowGap)
        if (Math.abs(gap - rowGap) > 1)
          found.push(
            `notice spacing: ${gap.toFixed(1)} px under the field's last row, wanted the field's ${rowGap} px row gap (65 NS6c.12)`,
          )
        // 65 NS6d.5: the Notice and the next item of its section field are
        // 8 px apart (--space-2). 12 px before the section's Save (its
        // --space-1 margin on top of the same 8 px), per the NS6d designer review.
        const next = shown(notice.nextElementSibling, 'nextElementSibling')
        if (next !== null) {
          const below = next.getBoundingClientRect().top - notice.getBoundingClientRect().bottom
          const wanted = next.classList.contains('section-save') ? 12 : 8
          if (Math.abs(below - wanted) > 1)
            found.push(
              `notice spacing: ${below.toFixed(1)} px between the notice and the next item, wanted ${wanted} px (${wanted === 12 ? 'before the section Save' : '--space-2, 65 NS6d.5'})`,
            )
        }
        continue
      }
      if (prev.tagName !== 'DL' || !prev.classList.contains('assets')) continue
      const gap = notice.getBoundingClientRect().top - prev.getBoundingClientRect().bottom
      if (Math.abs(gap - 12) > 1)
        found.push(`notice spacing: ${gap.toFixed(1)} px under its value list, wanted 12 (36 NS3b.10)`)
    }
    return found
  })
}

/** 125 MW125.10: the command is not cut and has no scroll box, shows the whole
 *  text, and its Copy button stands inside the fieldset, centred on the first
 *  line of the command. */
async function grantCommand(page) {
  return page.evaluate(() => {
    const code = document.querySelector('#settings-models-dir-grant')
    const field = code && code.closest('fieldset')
    const button = field && field.querySelector('button.ot-add')
    if (!code || !button) return ['grant command: no command or Copy button (125 MW125.10)']
    const found = []
    const want =
      'icacls "D:\\shared-storage\\llama-models\\quantized-gguf-collection-2026-12" /grant "*S-1-5-80-0:(OI)(CI)RX"'
    if (code.textContent !== want) found.push(`grant command: reads ${code.textContent} (125 MW125.6)`)
    if (code.scrollWidth > code.clientWidth)
      found.push(`grant command: scrollWidth ${code.scrollWidth} over clientWidth ${code.clientWidth} (125 MW125.10)`)
    const b = button.getBoundingClientRect()
    if (b.right > field.getBoundingClientRect().right + 0.5)
      found.push('grant command: the Copy button leaves the fieldset (125 MW125.10)')
    const range = document.createRange()
    range.selectNodeContents(code)
    const first = range.getClientRects()[0]
    const off = Math.abs((b.top + b.bottom) / 2 - (first.top + first.bottom) / 2)
    if (off > 1) found.push(`grant command: the Copy button is ${off.toFixed(1)} px off the first line's centre (125 MW125.10)`)
    return found
  })
}

/** 65 NS6d.3, the sentence case: the short path of the saved status
 *  (/srv/models in p[role="status"]) may break only where the browser breaks
 *  after a "/" or a "-" (Firefox: "/srv/" then "models"), never mid-segment.
 *  Each character of the span is read through its own Range; the characters
 *  are grouped by rendered line top, in document order. Every line but the
 *  last must end with "/" or "-", else the path was cut. */
async function pathWhole(page, width) {
  if (width !== 320) return []
  return page.evaluate(() => {
    const el = document.querySelector('main p[role="status"] .mono')
    if (!el) return ['path whole: no span.mono path in the saved status (65 NS6d.3)']
    const text = el.textContent.trim()
    if (text !== '/srv/models')
      return [`path whole: the saved path is "${text}", wanted "/srv/models" (65 NS6d.3)`]
    const lines = new Map()
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
    for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
      for (let i = 0; i < node.data.length; i++) {
        const range = document.createRange()
        range.setStart(node, i)
        range.setEnd(node, i + 1)
        const rect = range.getClientRects()[0]
        if (!rect || rect.width === 0) continue
        const key = Math.round(rect.top)
        lines.set(key, (lines.get(key) ?? '') + node.data[i])
      }
    }
    const rendered = [...lines.entries()].sort((a, b) => a[0] - b[0]).map(([, s]) => s)
    if (rendered.join('') !== text)
      return [`path whole: the characters of "${text}" are not all rendered (65 NS6d.3)`]
    const found = []
    for (const line of rendered.slice(0, -1))
      if (!line.endsWith('/') && !line.endsWith('-'))
        found.push(`path whole: "/srv/models" is cut after "${line}", wanted a cut only after "/" or "-" (65 NS6d.3)`)
    return found
  })
}

/** Brief 43 (42 DR.6): the Draft model file list of a repo, its radios' labels
 *  and the two shared rows. */
async function draftRows(page, width) {
  return page.evaluate((w) => {
    const found = []
    const list = [...document.querySelectorAll('main fieldset.hf-quants')].find(
      (f) => f.querySelector('legend .visually-hidden')?.textContent.trim() === 'Draft model',
    )
    if (!list) return ['draft rows: no Draft model file list (42 DR.6)']
    const rects = (node) => {
      const r = document.createRange()
      r.selectNodeContents(node)
      return [...r.getClientRects()].filter((q) => q.width > 0)
    }
    const textNodes = (el) => {
      const out = []
      const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
      for (let n = walker.nextNode(); n; n = walker.nextNode())
        if (n.textContent.trim()) out.push(n)
      return out
    }
    const labels = [...list.querySelectorAll(':scope > .field-control > label')]
    for (const label of labels) {
      const right = label.querySelector('input[type="radio"]').getBoundingClientRect().right
      for (const n of textNodes(label))
        for (const r of rects(n))
          if (r.left < right - 1)
            found.push(`draft rows: "${n.textContent.trim().slice(0, 40)}" starts left of its radio at ${w} px (42 DR.6)`)
    }
    for (const n of textNodes(list)) {
      if (!n.textContent.includes('llama.cpp\u00a0default')) continue
      const tops = rects(n).map((r) => r.top)
      if (tops.length && Math.max(...tops) - Math.min(...tops) > 1)
        found.push(`draft rows: "llama.cpp default" breaks across lines at ${w} px (42 DR.6)`)
    }
    if (document.querySelector('main').textContent.includes("llama.cpp's default"))
      found.push("draft rows: \"llama.cpp's default\" with a plain space in main (42 DR.6)")
    const texts = labels.map((l) => l.textContent)
    if (!texts.some((t) => t.includes('Model: q4_k_s (alt/')))
      found.push('draft rows: no row Model: q4_k_s (alt/...) (42 DR.2)')
    if (!texts.some((t) => t.includes('Model: plain/model-without-tag.gguf')))
      found.push('draft rows: no row Model: plain/model-without-tag.gguf (42 DR.2)')
    return found
  }, width)
}

/** Brief 43 (43.4, 43.8) amended by brief 74 (NP.11): the Speculative decoding card's n-gram groups. */
async function ngramCard(page, width) {
  return page.evaluate((w) => {
    const found = []
    const body = document.getElementById('model-profile-card-speculative-decoding-body')
    if (!body) return ['ngram: no Speculative decoding body (43 1)']
    const first = body.querySelector('p')
    if (!first || !first.classList.contains('intro'))
      found.push('ngram: the first paragraph of the card is not p.intro (43 1)')
    if (w === 1280 && first) {
      const lh = parseFloat(getComputedStyle(first).lineHeight)
      const lines = Math.round(first.getBoundingClientRect().height / lh)
      if (lines > 3) found.push(`ngram: the intro runs ${lines} lines at 1280 px, not 3 (74 NP.11)`)
    }
    // The page's rhythm (42 NG.12): an n-gram group's h4 sits over its first
    // box as the unchanged Draft model group's h4 does, within 1 px.
    const draftH4 = [...body.querySelectorAll('h4')].find((x) => x.textContent.trim() === 'Draft model')
    const draftField = draftH4?.closest('.subgroup')?.querySelector('fieldset')
    const draftGap = draftH4 && draftField ? draftField.getBoundingClientRect().top - draftH4.getBoundingClientRect().bottom : NaN
    if (Number.isNaN(draftGap)) found.push('ngram: no Draft model group to measure the h4 gap against (42 NG.12)')
    for (const cb of body.querySelectorAll('input[type="checkbox"][id^="model-profile-spec-type:"][id$="-control"]')) {
      const group = cb.closest('.subgroup')
      const h4 = cb.closest('h4')
      const head = cb.closest('.group-head')
      if (!group || !h4 || !head) {
        found.push(`ngram: ${cb.id} is not in an h4 inside a .group-head (74 NP.1)`)
        continue
      }
      if (w === 1280) {
        // 74 NP.11 (replaces 42 NG.12's label check): the box is centred on its h4
        // and starts where the Draft model h4 starts.
        const a = h4.getBoundingClientRect()
        const b = cb.getBoundingClientRect()
        const dy = Math.abs((a.top + a.bottom) / 2 - (b.top + b.bottom) / 2)
        if (dy > 1) found.push(`ngram: ${cb.id} centre is ${dy.toFixed(1)} px off its h4's centre at 1280 px (74 NP.11)`)
        if (draftH4) {
          const dx = Math.abs(b.left - draftH4.getBoundingClientRect().left)
          if (dx > 1) found.push(`ngram: ${cb.id} starts ${dx.toFixed(1)} px from the Draft model h4's left edge (74 NP.11)`)
        }
      }
      const note = group.querySelector('p.note')
      if (note) {
        // 74 NP.4 (replaces 43 3's order): the head line, then the note.
        if (!(head.getBoundingClientRect().top < note.getBoundingClientRect().top))
          found.push(`ngram: ${cb.id} order is not head line, note (74 NP.4)`)
      }
      const wrap = group.querySelector('[id$="-fields"]')
      // 74 NP.11: a refused save leaves the refused line between the head line
      // and the wrapper (74 NP.7): the gap below would measure across it, so
      // the check skips while that line stands.
      const refused = group.querySelector('[id$="-refused"]')
      if (wrap && !wrap.hidden && w === 1280 && !refused && !Number.isNaN(draftGap)) {
        // 74 NP.11 (replaces 42 NG.12's gap): head line bottom to the first fieldset.
        const first = wrap.querySelector('fieldset')
        if (first) {
          const dist = first.getBoundingClientRect().top - head.getBoundingClientRect().bottom
          if (Math.abs(dist - draftGap) > 1)
            found.push(`ngram: ${cb.id} first fieldset sits ${dist.toFixed(1)} px under its head line, not the Draft model group's ${draftGap.toFixed(1)} px (74 NP.11)`)
        }
      }
    }
    for (const el of body.querySelectorAll('[id$="-fields"]')) {
      if (!el.hidden) continue
      if (getComputedStyle(el).display !== 'none') found.push(`ngram: ${el.id} is hidden but displayed (43 4)`)
      if (el.querySelector('[id^="model-profile-spec-type:"]')) found.push(`ngram: ${el.id} holds a box (43 4)`)
    }
    for (const box of body.querySelectorAll('input[type="checkbox"][aria-expanded]')) {
      const target = document.getElementById(box.getAttribute('aria-controls') ?? '')
      if (!target) {
        found.push(`ngram: ${box.id} names no wrapper (43 4)`)
        continue
      }
      const expanded = box.getAttribute('aria-expanded') === 'true'
      if (target.hidden === expanded)
        found.push(`ngram: ${box.id} is aria-expanded=${box.getAttribute('aria-expanded')} but its wrapper is ${target.hidden ? 'hidden' : 'shown'} (43 4)`)
    }
    if (document.getElementById('model-profile-spec-ngram-simple-size-n-error')) {
      const box = document.getElementById('model-profile-spec-type:ngram-simple-control')
      if (document.activeElement !== box) found.push('ngram: focus is not on the ngram-simple box after its error (43 8)')
      const bar = document.querySelector('main .save-bar')
      if (box && bar) {
        const a = box.getBoundingClientRect()
        const b = bar.getBoundingClientRect()
        if (a.bottom > b.top && a.top < b.bottom) found.push('ngram: the focused box is under the sticky Save bar (2.4.11)')
      }
      // 74 NP.11: the refused line is shown under the head line, above the wrapper, inside the card body.
      const line = document.getElementById('model-profile-group-ngram-simple-refused')
      const head = box?.closest('.group-head')
      const wrap = document.getElementById('model-profile-group-ngram-simple-fields')
      if (!line || getComputedStyle(line).display === 'none') found.push('ngram: no refused line under ngram-simple after its error (74 NP.7)')
      else if (head && wrap) {
        const r = line.getBoundingClientRect()
        const bodyRect = body.getBoundingClientRect()
        if (!(r.top >= head.getBoundingClientRect().bottom - 1 && r.bottom <= wrap.getBoundingClientRect().top + 1))
          found.push('ngram: the refused line is not between the head line and the wrapper (74 NP.11)')
        if (r.right > bodyRect.right + 1) found.push('ngram: the refused line runs past the card body (74 NP.11)')
      }
    }
    if (w === 320) {
      const h = [...body.querySelectorAll('h4')].find((x) => x.textContent.trim() === 'Draft model')
      const lh = parseFloat(h ? getComputedStyle(h).lineHeight : 'NaN')
      if (!h) found.push('ngram: no Draft model h4 (43 1.2)')
      else if (lh && h.getBoundingClientRect().height > 1.5 * lh)
        found.push('ngram: the Draft model h4 wraps at 320 px (43 1.2)')
    }
    return found
  }, width)
}

/** Brief 50 (CM7f, 50.4): Create and Cancel keep their page y while the POST
 *  is held. The probe presses Create itself (the stub holds the POST), so the
 *  positions are read before the press and again while the button is busy. */
async function createSending(page, width) {
  const measure = () =>
    page.evaluate((cancel) => {
      const submit = document.getElementById('create-button')
      const back = [...document.querySelectorAll('main .save-actions button')].find(
        (b) => b.textContent.trim() === cancel,
      )
      if (!submit || !back) return null
      return {
        submit: submit.getBoundingClientRect().top + window.scrollY,
        cancel: back.getBoundingClientRect().top + window.scrollY,
      }
    }, S['create-cancel'])
  const before = await measure()
  if (before === null) return ['create sending: no Create or Cancel in the form (50.4)']
  await page.click('#create-button')
  try {
    await page.waitForSelector('#create-button[aria-disabled="true"]', { timeout: RENDER_MS })
  } catch {
    return ['create sending: Create is not aria-disabled while the POST is held (48.2)']
  }
  const held = await measure()
  const found = []
  for (const k of ['submit', 'cancel']) {
    const moved = held[k] - before[k]
    if (Math.abs(moved) > 1)
      found.push(`create sending: ${k === 'submit' ? 'Create' : 'Cancel'} moved ${moved.toFixed(1)} px while the POST is held, at ${width} px (50.4)`)
  }
  return found
}

/** Brief 50 (50.5, 50.6): the panel's surface is the table card's, and the bar
 *  paints its track and, when it has a value, its accent; a starting bar paints
 *  no accent. Pixels are read from the bar's own screenshot (PNG, decoded here). */
async function downloadPaint(page, width) {
  const bar = page.locator('main section.download-panel progress').first()
  if (!(await shows(bar))) return ['download paint: no bar in the panel (50.6)']
  const colours = await page.evaluate(() => {
    const paint = (css) => {
      const d = document.createElement('div')
      d.style.background = css
      document.body.appendChild(d)
      const c = getComputedStyle(d).backgroundColor
      d.remove()
      return c
    }
    const panel = document.querySelector('main section.download-panel')
    const table = document.querySelector('main .table-scroll')
    return {
      accent: paint('var(--accent)'),
      line: paint('var(--line)'),
      panel: panel ? getComputedStyle(panel).backgroundColor : null,
      table: table ? getComputedStyle(table).backgroundColor : null,
    }
  })
  const found = []
  if (colours.table !== null && colours.panel !== colours.table)
    found.push(`download paint: the panel is ${colours.panel}, the table card ${colours.table}, at ${width} px (50.5)`)
  const hasValue = await bar.evaluate((el) => el.hasAttribute('value'))
  // WebKit's Playwright screenshot inserts a stylesheet, which its CSP refuses:
  // the violations recorded during the screenshot are the screenshot's, so they
  // are dropped here. Every other violation of the state is still reported.
  const before = await page.evaluate(() => (window.__csp || []).length)
  const px = decodePng(await bar.screenshot({ caret: 'initial' }))
  await page.evaluate((n) => (window.__csp || []).splice(n), before)
  const near = (rgb, target) => {
    const t = target.match(/\d+/g).map(Number)
    return Math.abs(rgb[0] - t[0]) <= 12 && Math.abs(rgb[1] - t[1]) <= 12 && Math.abs(rgb[2] - t[2]) <= 12
  }
  let accent = 0
  let line = 0
  const total = px.w * px.h
  for (let i = 0; i < total; i++) {
    const o = i * px.bpp
    const rgb = [px.data[o], px.data[o + 1], px.data[o + 2]]
    if (near(rgb, colours.accent)) accent++
    if (near(rgb, colours.line)) line++
  }
  if (line < total * 0.01)
    found.push(`download paint: the bar shows no track (${line} of ${total} pixels), at ${width} px (50.6)`)
  if (hasValue && accent < total * 0.01)
    found.push(`download paint: the running bar shows no accent (${accent} of ${total} pixels), at ${width} px (50.6)`)
  if (!hasValue && accent > 0)
    found.push(`download paint: the starting bar shows accent (${accent} pixels), at ${width} px (50.6)`)
  return found
}

/** Decodes an 8-bit, non-interlaced RGB or RGBA PNG (Playwright's screenshots). */
function decodePng(buf) {
  let pos = 8
  let w = 0
  let h = 0
  let ctype = 0
  const idat = []
  while (pos < buf.length) {
    const len = buf.readUInt32BE(pos)
    const type = buf.toString('latin1', pos + 4, pos + 8)
    const data = buf.subarray(pos + 8, pos + 8 + len)
    pos += 12 + len
    if (type === 'IHDR') {
      w = data.readUInt32BE(0)
      h = data.readUInt32BE(4)
      if (data[8] !== 8 || data[12] !== 0 || (data[9] !== 2 && data[9] !== 6))
        throw new Error(`png: depth ${data[8]}, colour type ${data[9]}, interlace ${data[12]}`)
      ctype = data[9]
    } else if (type === 'IDAT') idat.push(data)
    else if (type === 'IEND') break
  }
  const bpp = ctype === 6 ? 4 : 3
  const stride = w * bpp
  const raw = zlib.inflateSync(Buffer.concat(idat))
  const out = Buffer.alloc(stride * h)
  let prev = Buffer.alloc(stride)
  for (let y = 0; y < h; y++) {
    const filter = raw[y * (stride + 1)]
    const src = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1))
    const cur = out.subarray(y * stride, (y + 1) * stride)
    for (let x = 0; x < stride; x++) {
      const a = x >= bpp ? cur[x - bpp] : 0
      const b = prev[x]
      const c = x >= bpp ? prev[x - bpp] : 0
      let v = src[x]
      if (filter === 1) v += a
      else if (filter === 2) v += b
      else if (filter === 3) v += (a + b) >> 1
      else if (filter === 4) {
        const p = a + b - c
        const pa = Math.abs(p - a)
        const pb = Math.abs(p - b)
        const pc = Math.abs(p - c)
        v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c
      }
      cur[x] = v & 255
    }
    prev = cur
  }
  return { w, h, bpp, data: out }
}

/** Brief 50 (50.7, 50.8, 50.9), on the held download's page: the refused Save
 *  scrolls the Model file box to its top (its notice at y 0 or more, its
 *  combobox between y 0 and the Save bar), the notice sits 12 px under the
 *  Engine row (dl.assets), and at 1280 px each held line is at most 4 lines. */
async function heldGeometry(page, width) {
  return page.evaluate((w) => {
    const found = []
    const body = document.getElementById('model-profile-assets-body')
    const notice = body?.querySelector('p.notice')
    const engine = notice?.closest('.source-picker')?.previousElementSibling
    if (!body || !engine || !notice) return ['held geometry: no notice under the Engine row (50.9)']
    const gap = notice.getBoundingClientRect().top - engine.getBoundingClientRect().bottom
    if (Math.abs(gap - 12) > 1) found.push(`held geometry: the notice starts ${gap.toFixed(1)} px under the Engine row, wanted 12 at ${w} px (50.9)`)
    const combo = document.activeElement
    const bar = document.querySelector('.save-bar')
    if (!combo || combo.getAttribute('role') !== 'combobox') found.push(`held geometry: the focus is not on a combobox after the refused save at ${w} px (50.7)`)
    else {
      const top = notice.getBoundingClientRect().top
      const picker = notice.closest('.source-picker')
      const error = picker?.querySelector('.field-error') ?? picker
      const errBottom = error.getBoundingClientRect().bottom
      const barTop = bar ? bar.getBoundingClientRect().top : Infinity
      // The notice must start in view when the span from it to the error line
      // fits above the Save bar; otherwise the error line itself must clear it.
      if (errBottom - top <= barTop) {
        if (top < -0.5) found.push(`held geometry: the notice starts at y ${top.toFixed(1)} after the refused save, at ${w} px (50.7)`)
      } else if (errBottom > barTop) found.push(`held geometry: the error line ends at ${errBottom.toFixed(1)}, under the Save bar at ${barTop.toFixed(1)}, at ${w} px (50.7)`)
      const r = combo.getBoundingClientRect()
      const limit = bar ? bar.getBoundingClientRect().top : Infinity
      if (r.top < -0.5 || r.bottom > limit) found.push(`held geometry: the focused combobox lies at ${r.top.toFixed(1)} to ${r.bottom.toFixed(1)}, not between 0 and the Save bar at ${w} px (50.7)`)
    }
    if (w === 1280) {
      for (const p of body.querySelectorAll('fieldset p.after-radios')) {
        const cs = getComputedStyle(p)
        const lh = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.2
        const lines = Math.round(p.getBoundingClientRect().height / lh)
        if (lines > 4) found.push(`held geometry: a held line takes ${lines} lines at 1280 px, wanted at most 4 (50.8)`)
      }
    }
    return found
  }, width)
}

// Brief 53 (fe/briefs/53-clash-line-and-start-from.md, section 3). clashGeometry:
// the clash line is body size (53.1), a visible box after Use this value sits
// 8 px under it (53.2), and on the entry page at 1280 px the line and its button
// start at the first GPU row's label (53.4). Gates itself: 53.4 needs the GPUs line.
/** Brief 57 WA.12: the Web UI's confirm group in the control column (its left
 *  edge the box's), --space-3 under Move web UI..., its stacked children
 *  --space-3 apart (the `.confirm-group` rhythm, amended in review), Move and
 *  Cancel on one row from the group's left edge, --space-2 apart. */
async function webConfirmGeometry(page, width) {
  return page.evaluate((w) => {
    const found = []
    const g = document.getElementById('settings-web-confirm')
    const box = document.getElementById('settings-web-port-control')
    const save = document.getElementById('settings-web-save')
    if (!g || !box || !save) return [`web confirm: group, box or button missing at ${w} px`]
    const r = (n) => Math.round(n * 10) / 10
    const gr = g.getBoundingClientRect()
    const bl = box.getBoundingClientRect().left
    if (Math.abs(gr.left - bl) > 1)
      found.push(`web confirm: group left ${r(gr.left)} != box left ${r(bl)} at ${w} px (57 WA.12)`)
    const under = gr.top - save.getBoundingClientRect().bottom
    if (Math.abs(under - 12) > 1)
      found.push(`web confirm: ${r(under)} px under Move web UI, wanted 12 at ${w} px (57 WA.12)`)
    const kids = [...g.children]
    // Move and Cancel on one row, apart (they touched before the review).
    const mv = document.getElementById('settings-web-move')
    const cn = document.getElementById('settings-web-confirm-cancel')
    if (mv && cn) {
      const a = mv.getBoundingClientRect()
      const b = cn.getBoundingClientRect()
      if (Math.abs(a.top - b.top) > 1) found.push(`web confirm: Move and Cancel not on one row at ${w} px (57 WA.12)`)
      else if (b.left - a.right < 7) found.push(`web confirm: Move and Cancel ${r(b.left - a.right)} px apart, wanted 8 at ${w} px (57 WA.12)`)
      if (Math.abs(a.left - gr.left) > 1) found.push(`web confirm: Move starts ${r(a.left - gr.left)} px into the group, wanted 0 at ${w} px (57 WA.12)`)
    }
    for (let i = 1; i < kids.length; i++) {
      const a = kids[i - 1].getBoundingClientRect()
      const b = kids[i].getBoundingClientRect()
      const name = `${kids[i - 1].id || kids[i - 1].tagName} to ${kids[i].id || kids[i].tagName}`
      if (b.top >= a.bottom - 1) {
        if (Math.abs(b.top - a.bottom - 12) > 1)
          found.push(`web confirm: ${name} ${r(b.top - a.bottom)} px apart, wanted 12 at ${w} px (57 WA.12)`)
      }
    }
    for (const k of kids) {
      const kr = k.getBoundingClientRect()
      if (kr.right > gr.right + 1)
        found.push(`web confirm: ${k.id || k.tagName} ends ${r(kr.right - gr.right)} px past the group at ${w} px`)
    }
    return found
  }, width)
}

/** 64 LO2b review: the confirm's local Notice, a loopback target seen from a
 *  page that is not loopback. The icon sits beside the sentence (the sentence's
 *  top is above the icon's bottom, its left right of the icon's right), the
 *  command (code) starts at the icon's left, and the page does not scroll
 *  sideways. */
async function localNoticeGeometry(page, width) {
  return page.evaluate((w) => {
    const found = []
    const n = document.getElementById('settings-web-confirm-local')
    if (!n) return [`local notice: missing at ${w} px (64 LO2b)`]
    const icon = n.querySelector(':scope > svg.icon')
    const text = n.querySelector(':scope > span')
    const code = n.querySelector(':scope > code')
    if (!icon || !text || !code)
      return [`local notice: icon, sentence or command missing at ${w} px (64 LO2b)`]
    const r = (v) => Math.round(v * 10) / 10
    const ic = icon.getBoundingClientRect()
    const tx = text.getBoundingClientRect()
    const cd = code.getBoundingClientRect()
    if (!(tx.top < ic.bottom))
      found.push(`local notice: sentence top ${r(tx.top)} px under the icon's bottom ${r(ic.bottom)} px at ${w} px (64 LO2b)`)
    if (!(tx.left >= ic.right))
      found.push(`local notice: sentence left ${r(tx.left)} px not right of the icon's right ${r(ic.right)} px at ${w} px (64 LO2b)`)
    if (Math.abs(cd.left - ic.left) > 1)
      found.push(`local notice: command left ${r(cd.left)} px, not the icon's left ${r(ic.left)} px, at ${w} px (64 LO2b)`)
    const scroll = document.documentElement.scrollWidth
    if (scroll > w) found.push(`local notice: scrollWidth ${scroll} > ${w} at ${w} px (64 LO2b)`)
    return found
  }, width)
}

/** The text pass's form of localNoticeGeometry: TEXT_PROBES get the page only. */
function localNoticeText(page) {
  return localNoticeGeometry(page, TEXT_WIDTH)
}

/** Brief 57 WA.12: the moved panel on the sign-in panel's surface (a shadow, a
 *  transparent border forced colours draw), at most 36rem, centred in main,
 *  the link and the command inside it. */
async function movedPanelGeometry(page, width) {
  return page.evaluate((w) => {
    const out = []
    const p = document.getElementById('moved')
    const m = document.getElementById('main')
    if (!p || !m) return [`moved panel: missing at ${w} px`]
    const r = (n) => Math.round(n * 10) / 10
    const cs = getComputedStyle(p)
    const pr = p.getBoundingClientRect()
    const mr = m.getBoundingClientRect()
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize)
    if (pr.width > 36 * rem + 1) out.push(`moved panel: ${r(pr.width)} px wide, over 36rem at ${w} px (57 WA.12)`)
    if (cs.boxShadow === 'none') out.push(`moved panel: no shadow at ${w} px (57 WA.12)`)
    if (cs.borderTopStyle === 'none') out.push(`moved panel: no border for forced colours at ${w} px (57 WA.12)`)
    const left = pr.left - mr.left
    const right = mr.right - pr.right
    if (Math.abs(left - right) > 2) out.push(`moved panel: not centred in main (${r(left)} left, ${r(right)} right) at ${w} px (57 WA.12)`)
    for (const id of ['moved-link', 'moved-command']) {
      const e = document.getElementById(id)
      if (!e) continue
      const er = e.getBoundingClientRect()
      if (er.right > pr.right + 1) out.push(`moved panel: ${id} ends ${r(er.right - pr.right)} px past the panel at ${w} px (57 WA.12)`)
    }
    return out
  }, width)
}

async function clashGeometry(page, width) {
  return page.evaluate((w) => {
    const found = []
    // A visually hidden span (the 1x1 `#...-changed` of a control) is no box.
    const visible = (el) => {
      if (el.hidden || el.classList.contains('visually-hidden')) return false
      const r = el.getBoundingClientRect()
      return r.height > 0 && r.width > 0 && getComputedStyle(el).visibility !== 'hidden'
    }
    const lines = [...document.querySelectorAll('main p.field-elsewhere')]
    if (lines.length === 0) return [`clash geometry: no clash line on the page at ${w} px (53.1)`]
    const ref = document.createElement('p')
    ref.style.fontSize = 'var(--fs-body)'
    document.querySelector('main').appendChild(ref)
    const body = parseFloat(getComputedStyle(ref).fontSize)
    ref.remove()
    lines.forEach((line, i) => {
      const size = parseFloat(getComputedStyle(line).fontSize)
      if (Math.abs(size - body) > 0.5)
        found.push(`clash geometry: clash line ${i + 1} is ${size} px, the body is ${body} px, at ${w} px (53.1)`)
    })
    const nextBox = (node, stop) => {
      for (let at = node; at && at !== stop; at = at.parentElement)
        for (let s = at.nextElementSibling; s; s = s.nextElementSibling) if (visible(s)) return s
      return null
    }
    for (const line of lines) {
      const use = line.nextElementSibling
      if (!use || use.tagName !== 'BUTTON') {
        found.push(`clash geometry: no Use this value button after a clash line at ${w} px (53.2)`)
        continue
      }
      const box = use.closest('.field, .source-picker, fieldset')
      const next = box ? nextBox(use, box) : null
      if (!next) {
        // Last visible box of its field: the field below does not move, so the
        // button adds no margin of its own (a proxy for the next field's top,
        // which has no baseline here).
        const mb = parseFloat(getComputedStyle(use).marginBottom)
        if (Math.abs(mb) > 0.5)
          found.push(`clash geometry: Use this value, the field's last box, has margin-bottom ${mb} px, wanted 0 (the next field moves) at ${w} px (53.2)`)
        continue
      }
      const gap = next.getBoundingClientRect().top - use.getBoundingClientRect().bottom
      if (Math.abs(gap - 8) > 1)
        found.push(`clash geometry: ${gap.toFixed(1)} px from Use this value to the next box, wanted 8, at ${w} px (53.2)`)
    }
    // Brief 54 (54.1, 54.2, 54.3): the line's room above and below. The box above
    // is the nearest visible box before the line, walking up to the parent's
    // previous sibling (the file picker's after-block holds the line first).
    const prevBox = (node, stop) => {
      for (let at = node; at && at !== stop; at = at.parentElement)
        for (let s = at.previousElementSibling; s; s = s.previousElementSibling) if (visible(s)) return s
      return null
    }
    for (const line of lines) {
      const box = line.closest('.field, .source-picker, fieldset')
      const above = box ? prevBox(line, box) : null
      if (!above) {
        found.push(`clash geometry: no visible box above a clash line at ${w} px (54.1)`)
      } else {
        // 8 px after a control or a control's row, 16 px after a text line (a paragraph).
        const wanted = above.tagName === 'P' ? 16 : 8
        const top = line.getBoundingClientRect().top - above.getBoundingClientRect().bottom
        if (Math.abs(top - wanted) > 1)
          found.push(`clash geometry: ${top.toFixed(1)} px above the clash line, wanted ${wanted} after a ${above.tagName === 'P' ? 'text line' : 'control'}, at ${w} px (${above.tagName === 'P' ? '54.3' : '54.1'})`)
      }
      const use = line.nextElementSibling
      if (use && use.tagName === 'BUTTON') {
        const under = use.getBoundingClientRect().top - line.getBoundingClientRect().bottom
        if (Math.abs(under - 8) > 1)
          found.push(`clash geometry: ${under.toFixed(1)} px from the clash line to Use this value, wanted 8, at ${w} px (54.2)`)
      }
    }
    const deviceLine = document.getElementById('model-profile-device-elsewhere')
    const firstLabel = document.querySelector('ul.gpu-rows label')
    if (w === 1280 && deviceLine && firstLabel) {
      const want = firstLabel.getBoundingClientRect().left
      const button = deviceLine.nextElementSibling
      if (Math.abs(deviceLine.getBoundingClientRect().left - want) > 1)
        found.push(`clash geometry: the GPUs line starts at x ${deviceLine.getBoundingClientRect().left.toFixed(1)}, the first row at ${want.toFixed(1)} (53.4)`)
      if (button && Math.abs(button.getBoundingClientRect().left - want) > 1)
        found.push(`clash geometry: Use this value starts at x ${button.getBoundingClientRect().left.toFixed(1)}, the first row at ${want.toFixed(1)} (53.4)`)
    }
    return found
  }, width)
}

// Brief 53 (section 3). startFromStack: the New model profile form's Start from
// choices, three with a pool, one per line at 8 px (53.5), at least 24 px high,
// and from 45em the legend's centre on the first choice's (53.6).
async function startFromStack(page, width) {
  return page.evaluate((w) => {
    const found = []
    const control = document.querySelector('main form .radio-list')
    if (!control) return [`start-from stack: no radio-list in the form at ${w} px (53.5)`]
    const labels = [...control.querySelectorAll(':scope > label')]
    if (labels.length !== 3) found.push(`start-from stack: ${labels.length} choices, wanted 3 with a pool, at ${w} px (53.5)`)
    const rects = labels.map((l) => l.getBoundingClientRect())
    rects.forEach((r, i) => {
      if (r.height < 24) found.push(`start-from stack: choice ${i + 1} is ${r.height.toFixed(1)} px high, wanted 24, at ${w} px (53.5)`)
      if (i === 0) return
      if (Math.abs(r.left - rects[0].left) > 1)
        found.push(`start-from stack: choice ${i + 1} starts at x ${r.left.toFixed(1)}, the first at ${rects[0].left.toFixed(1)}, at ${w} px (53.5)`)
      const gap = r.top - rects[i - 1].bottom
      if (Math.abs(gap - 8) > 1)
        found.push(`start-from stack: ${gap.toFixed(1)} px between choices ${i} and ${i + 1}, wanted 8, at ${w} px (53.5)`)
    })
    // Brief 54.6: the last choice's bottom to the next field's label top, 24 px at 1280.
    if (w === 1280 && rects.length > 0) {
      const fieldset = control.closest('fieldset')
      // A visually hidden node is no box (the `visible()` of clashGeometry).
      const visible = (el) => {
        if (el.hidden || el.classList.contains('visually-hidden')) return false
        const r = el.getBoundingClientRect()
        return r.height > 0 && r.width > 0 && getComputedStyle(el).visibility !== 'hidden'
      }
      let next = fieldset?.nextElementSibling
      while (next && !visible(next)) next = next.nextElementSibling
      const label = next?.querySelector('.field-label, label, legend')
      if (!label) found.push(`start-from stack: no next field label after Start from at ${w} px (54.6)`)
      else {
        const gap = label.getBoundingClientRect().top - rects[rects.length - 1].bottom
        if (Math.abs(gap - 24) > 1)
          found.push(`start-from stack: ${gap.toFixed(1)} px from the last Start from choice to the next field label, wanted 24, at ${w} px (54.6)`)
      }
    }
    if (w >= 720 && rects.length > 0) {
      const legend = control.closest('fieldset')?.querySelector('legend .field-label')
      if (!legend) found.push(`start-from stack: no legend label at ${w} px (53.6)`)
      else {
        const centre = (r) => r.top + r.height / 2
        const d = Math.abs(centre(legend.getBoundingClientRect()) - centre(rects[0]))
        if (d > 1) found.push(`start-from stack: the legend centre is ${d.toFixed(1)} px from the first choice, wanted 0, at ${w} px (53.6)`)
      }
    }
    return found
  }, width)
}

/** Brief 58 GS.12: the Switch row of the Gateway page: the track, its word and
 *  the state text centred on one line within 1 px at 1280 px; at every width
 *  the track and its word on one line, and nothing past the row's right edge. */
async function gatewaySwitchRow(page, width) {
  return page.evaluate((w) => {
    const found = []
    const row = document.querySelector('.gateway-switch')
    const sw = document.getElementById('settings-gateway-switch')
    const word = document.getElementById('settings-gateway-word')
    const state = document.getElementById('settings-gateway-state')
    if (!row || !sw || !word || !state) return ['gateway-switch-row: the row is missing (58 GS.2)']
    const mid = (e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2 }
    const r = row.getBoundingClientRect()
    if (Math.abs(mid(sw) - mid(word)) > 1)
      found.push(`gateway-switch-row: the word sits ${(mid(word) - mid(sw)).toFixed(1)} px off the track's centre at ${w} px (58 GS.12)`)
    if (w >= 1280 && Math.abs(mid(sw) - mid(state)) > 1)
      found.push(`gateway-switch-row: the state sits ${(mid(state) - mid(sw)).toFixed(1)} px off the track's centre at ${w} px (58 GS.12)`)
    for (const e of [sw, word, state])
      if (e.getBoundingClientRect().right > r.right + 0.5)
        found.push(`gateway-switch-row: #${e.id} passes the row's right edge at ${w} px (58 GS.12)`)
    return found
  }, width)
}

/** Brief 60 CU.9: the Client base URL row: at 1280 px, with the button beside
 *  the URL, the label's first line, the URL's first line and the Copy button
 *  share a centre within 1 px; at
 *  every width the button stays inside the viewport. */
async function gatewayClientUrlRow(page, width) {
  return page.evaluate((w) => {
    const found = []
    const url = document.getElementById('settings-gateway-client-url')
    const btn = document.getElementById('settings-gateway-client-url-copy')
    const dt = url?.closest('dd')?.previousElementSibling
    if (!url || !btn || !dt) return ['gateway-client-url-row: the row is missing (60 CU.1)']
    // The first line's centre of a text box: its top plus half a line.
    const line = (e) => {
      const r = e.getBoundingClientRect()
      const cs = getComputedStyle(e)
      return r.top + parseFloat(cs.paddingTop) + parseFloat(cs.lineHeight) / 2
    }
    const b = btn.getBoundingClientRect()
    const mid = b.top + b.height / 2
    // Beside the URL (its first line within the button's box) the three
    // centres agree; a URL too long for the line puts the button under it.
    const beside = b.top < line(url) && line(url) < b.bottom
    if (w >= 1280 && beside) {
      if (Math.abs(line(url) - mid) > 1)
        found.push(`gateway-client-url-row: the URL sits ${(line(url) - mid).toFixed(1)} px off the button's centre at ${w} px (60 CU.9)`)
      if (Math.abs(line(dt) - mid) > 1)
        found.push(`gateway-client-url-row: the label sits ${(line(dt) - mid).toFixed(1)} px off the button's centre at ${w} px (60 CU.9)`)
    }
    if (b.right > document.documentElement.clientWidth + 0.5)
      found.push(`gateway-client-url-row: the Copy button passes the viewport at ${w} px (60 CU.9)`)
    return found
  }, width)
}

/** Brief 123 SL123.11, .12: the section's end starts at the port field's left
 *  edge and ends no further right than the introduction; from 45em the lines
 *  after a field end no further right either. */
async function gatewaySectionEnd(page, width) {
  return page.evaluate((w) => {
    const found = []
    const port = document.getElementById('gateway-settings-port-control')
    const save = document.getElementById('gateway-settings-save')
    const end = save?.parentElement
    const intro = end?.parentElement.querySelector('h2 + p.intro:has(+ fieldset)')
    if (!port || !save || !intro) return ['gateway-section-end: the section is missing (SL123.11)']
    const box = (e) => e.getBoundingClientRect()
    for (const id of ['save', 'restart-note', 'confirm']) {
      const e = document.getElementById(`gateway-settings-${id}`)
      if (e && Math.abs(box(e).left - box(port).left) > 1)
        found.push(`gateway-section-end: ${id} starts at ${box(e).left} px, the port field at ${box(port).left} px at ${w} px (SL123.11)`)
    }
    if (box(end).right > box(intro).right + 1)
      found.push(`gateway-section-end: the wrapper ends at ${box(end).right} px, the introduction at ${box(intro).right} px at ${w} px (SL123.11)`)
    if (w >= 720)
      for (const p of end.parentElement.querySelectorAll('fieldset.field + p.intro, fieldset.field + p.notice'))
        if (box(p).right > box(intro).right + 1)
          found.push(`gateway-section-end: "${p.textContent.slice(0, 30)}" ends at ${box(p).right} px, the introduction at ${box(intro).right} px (SL123.12)`)
    return found
  }, width)
}

/** Brief 133 133.27, .28: the switching group's margins, the summary's target,
 *  each default's text beside or under its own first word, never under the
 *  box, and from 45em the lines after a field in the control column. */
async function gatewaySwitching(page, width) {
  return page.evaluate((w) => {
    const found = []
    const more = document.getElementById('gateway-settings-switch-more')
    const port = document.getElementById('gateway-settings-port-control')
    const summary = more?.querySelector('summary')
    const stay = document.getElementById('gateway-settings-switch-stay-box')
    const title = [...document.querySelectorAll('main h3')].find(
      (h) => stay && h.compareDocumentPosition(stay) & Node.DOCUMENT_POSITION_FOLLOWING && h.parentElement.contains(stay),
    )
    if (!more || !port || !summary || !title) return ['gateway-switching: the group is missing (133.13)']
    const token = (name) => {
      const probe = document.createElement('div')
      probe.style.marginTop = `var(${name})`
      title.parentElement.append(probe)
      const px = getComputedStyle(probe).marginTop
      probe.remove()
      return px
    }
    for (const [e, name] of [[title, '--space-5'], [summary, '--space-4']])
      if (getComputedStyle(e).marginTop !== token(name))
        found.push(`gateway-switching: the ${e.tagName} has ${getComputedStyle(e).marginTop} above it, not ${name} (133.27)`)
    // 133 review M6: the closed fold leaves --space-4 above the section's end.
    const end = document.getElementById('gateway-settings-save')?.parentElement
    if (!more.open && end && getComputedStyle(end).marginTop !== token('--space-4'))
      found.push(`gateway-switching: the section end has ${getComputedStyle(end).marginTop} above it under the closed fold, not --space-4 (133.27)`)
    if (summary.getBoundingClientRect().height < 24)
      found.push(`gateway-switching: the summary is ${summary.getBoundingClientRect().height} px high at ${w} px (133.28)`)
    for (const box of document.querySelectorAll('input[id^="gateway-settings-switch-"][id$="-box"]')) {
      if (!box.checkVisibility()) continue
      const range = document.createRange()
      range.selectNodeContents(box.closest('label'))
      range.setStartAfter(box)
      const right = box.getBoundingClientRect().right
      if ([...range.getClientRects()].some((r) => r.width > 0 && r.left < right - 1))
        found.push(`gateway-switching: the text of ${box.id} goes under its box at ${w} px (133.28)`)
    }
    if (w >= 720)
      for (const p of title.parentElement.querySelectorAll('fieldset.field ~ p.intro, fieldset.field ~ p.notice')) {
        if (!(title.compareDocumentPosition(p) & Node.DOCUMENT_POSITION_FOLLOWING) || p === title.nextElementSibling) continue
        if (p.closest('.section-end') || !p.checkVisibility()) continue
        if (Math.abs(p.getBoundingClientRect().left - port.getBoundingClientRect().left) > 1)
          found.push(`gateway-switching: "${p.textContent.slice(0, 30)}" is not in the control column at ${w} px (133.27)`)
      }
    return found
  }, width)
}

/** Brief 123 SL123.13: at 320 px the client base URL's port is on one line. */
async function gatewayUrlPort(page, width) {
  if (width > 320) return []
  return page.evaluate(() => {
    const url = document.getElementById('settings-gateway-client-url')
    if (!url) return ['gateway-url-port: no client base URL (SL123.13)']
    const chars = []
    const walk = document.createTreeWalker(url, NodeFilter.SHOW_TEXT)
    for (let n = walk.nextNode(); n; n = walk.nextNode())
      for (let i = 0; i < n.length; i++) {
        const r = document.createRange()
        r.setStart(n, i)
        r.setEnd(n, i + 1)
        chars.push({ c: n.data[i], top: Math.round(r.getBoundingClientRect().top) })
      }
    const text = chars.map((x) => x.c).join('')
    const colon = text.lastIndexOf(':')
    const port = chars.slice(colon + 1, text.indexOf('/', colon))
    return new Set(port.map((x) => x.top)).size > 1
      ? ['gateway-url-port: the port is cut over two lines (SL123.13)']
      : []
  })
}

/** Brief 61 GK.3, GK.14 (as the GK2a review amends them): the API keys table.
 *  At 320 px: the Created and Created by columns hidden, the created line
 *  shown, the table inside its scroll box, every trash can inside the box, and
 *  an open confirm row spanning the table with its question wrapping inside
 *  the box. At 1280 px: the columns shown, the created line hidden, the date
 *  and the account name each on one line. */
async function gatewayTree(page, width) {
  return page.evaluate((w) => {
    const found = []
    // Brief 132 section 7 (LT4a): the tree, in the traffic window (brief 134).
    const section = document.querySelector('#gateway-routes')
    if (section === null) return ['gateway-tree: no section#gateway-routes']
    const tree = section.querySelector('.gateway-tree')
    // 134 LT134.7, .9: the box ends at the window's bottom, the bar is one row
    // at 1280 px and stays in sight however far the box is scrolled.
    const bottom = section.getBoundingClientRect().bottom
    if (Math.abs(bottom - window.innerHeight) > 1)
      found.push(`gateway-tree: the box ends at ${Math.round(bottom)} px, the window at ${window.innerHeight} (134 section 5)`)
    const bar = document.querySelector('.traffic-bar')
    if (bar === null) found.push('gateway-tree: no .traffic-bar (134 LT134.7)')
    else {
      const b = bar.getBoundingClientRect()
      if (w >= 1280 && b.height > 56)
        found.push(`gateway-tree: the bar is ${Math.round(b.height)} px high, not 56 at most (134 section 5)`)
      if (b.top < -1) found.push('gateway-tree: the bar is out of sight (134 LT134.9)')
    }
    for (const box of [section, tree, ...section.querySelectorAll('li.gateway-leaf')]) {
      if (box !== null && box.scrollWidth > box.clientWidth)
        found.push(`gateway-tree: ${box.className || box.id} is ${box.scrollWidth} px, its box ${box.clientWidth} px (132 LT132.10)`)
    }
    for (const a of section.querySelectorAll('.gateway-tree a')) {
      const r = a.getBoundingClientRect()
      if (r.height < 24 || r.width < 24)
        found.push(`gateway-tree: a link is ${Math.round(r.width)} x ${Math.round(r.height)} px (132 LT132.10)`)
    }
    if (tree === null) return found
    // Brief 135 section 7: the branch buttons, and the line to each path.
    for (const b of tree.querySelectorAll('h2 > button')) {
      const r = b.getBoundingClientRect()
      const node = b.closest('.gateway-node').getBoundingClientRect()
      if (r.height < 28) found.push(`gateway-tree: a branch button is ${Math.round(r.height)} px high (135 LT135.2)`)
      if (r.left < node.left - 1 || r.right > node.right + 1 || r.top < node.top - 1 || r.bottom > node.bottom + 1)
        found.push('gateway-tree: a branch button leaves its node (135 LT135.2)')
      const name = (b.querySelector('code') ?? b).getBoundingClientRect()
      const chevron = b.querySelector('svg').getBoundingClientRect()
      const oneLine = name.height < 2 * parseFloat(getComputedStyle(b).fontSize)
      if (oneLine && b.querySelector('code') !== null && Math.abs(name.top + name.height / 2 - chevron.top - chevron.height / 2) > 1)
        found.push('gateway-tree: the chevron is not centred on the name (135 section 7)')
    }
    if (w >= 1280) {
      const at = tree.querySelector('svg.gateway-lines').getBoundingClientRect()
      const tips = [...tree.querySelectorAll('svg.gateway-lines path.gateway-line')]
        .filter((p) => p.getAttribute('d'))
        .map((p) => {
          const end = p.getPointAtLength(p.getTotalLength())
          return [at.left + end.x, at.top + end.y]
        })
      for (const n of tree.querySelectorAll('.gateway-path > .gateway-node')) {
        const r = n.getBoundingClientRect()
        if (!tips.some(([x, y]) => Math.abs(x - r.left) <= 1 && Math.abs(y - r.top - r.height / 2) <= 1))
          found.push('gateway-tree: no line ends at the left edge of a path node (135 section 7)')
      }
    }
    const rights = [...tree.querySelectorAll('li.gateway-leaf .gateway-serving')].map((e) => e.getBoundingClientRect().right)
    if (w >= 1280 && rights.length > 0 && Math.max(...rights) - Math.min(...rights) > 1)
      found.push('gateway-tree: the right edges of the numbers differ (132 section 7)')
    const svg = tree.querySelector('svg.gateway-lines')
    const origin = svg.getBoundingClientRect()
    const ends = [...svg.querySelectorAll('path.gateway-line')]
      .filter((p) => p.getAttribute('d'))
      .map((p) => {
        const end = p.getPointAtLength(p.getTotalLength())
        return [origin.left + end.x, origin.top + end.y]
      })
    for (const leaf of tree.querySelectorAll('li.gateway-leaf')) {
      const r = leaf.getBoundingClientRect()
      const mid = r.top + r.height / 2
      if (!ends.some(([x, y]) => Math.abs(x - r.left) <= 1 && Math.abs(y - mid) <= 1))
        found.push('gateway-tree: no line ends at the left edge of a row, at half its height (132 LT132.9)')
      if (w < 1280) continue
      // 64 px only with the name on one line (the long names wrap).
      const named = leaf.querySelector('.gateway-leaf-name')
      const oneLine = named !== null && named.getBoundingClientRect().height < 2 * parseFloat(getComputedStyle(named).fontSize)
      if (oneLine && leaf.querySelector('.gateway-routes-reason') === null && Math.abs(r.height - 64) > 2)
        found.push(`gateway-tree: a row with no reason is ${Math.round(r.height)} px high, not 64 (132 LT132.10)`)
      const middle = (e) => {
        const b = e.getBoundingClientRect()
        return b.top + b.height / 2
      }
      const name = leaf.querySelector('.gateway-leaf-name')
      const state = leaf.querySelector('.gateway-leaf-state')
      if (name !== null && state !== null && Math.abs(middle(name) - middle(state)) > 1)
        found.push('gateway-tree: the name and the state are not centred on one line (132 section 7)')
      for (const part of leaf.querySelectorAll('.gateway-chips, .gateway-serving'))
        if (name !== null && part.textContent !== '' && Math.abs(middle(name) - middle(part)) > 1)
          found.push(`gateway-tree: ${part.className} is not centred on the name's line (132 section 7)`)
    }
    return found
  }, width)
}

/** Design review of brief 134 (LT134.25): at 960 px the rows of one instance
 *  are as high idle as with a count, 64 px with the name on one line. */
async function gatewayRows960(page, width) {
  if (width !== 1280) return []
  const size = page.viewportSize()
  await page.setViewportSize({ width: 960, height: size.height })
  await page.waitForTimeout(200)
  const found = await page.evaluate(() => {
    const found = []
    const rows = [...document.querySelectorAll('li.gateway-leaf')].filter((l) =>
      l.textContent.includes('Strata Swift'),
    )
    if (rows.length < 2) return ['gateway-rows-960: not two rows of the labelled instance']
    const heights = rows.map((l) => Math.round(l.getBoundingClientRect().height))
    if (Math.max(...heights) - Math.min(...heights) > 1)
      found.push(`gateway-rows-960: rows of ${heights.join(', ')} px, idle and counting (134 LT134.25)`)
    if (Math.max(...heights) > 66)
      found.push(`gateway-rows-960: a row is ${Math.max(...heights)} px high at 960 px, not 64 (134 LT134.25)`)
    return found
  })
  await page.setViewportSize(size)
  return found
}

/** Design review (LT135.5): reached by Tab, the fold button's focus ring is
 *  whole inside the window, the bar 56 px at most. */
async function gatewayFoldRing(page) {
  const button = page.locator('#gateway-traffic-fold')
  if ((await button.count()) === 0) return []
  await page.evaluate(() => document.querySelector('main h1').focus())
  await page.keyboard.press('Tab')
  return page.evaluate((wide) => {
    const found = []
    const b = document.querySelector('#gateway-traffic-fold')
    if (document.activeElement !== b) return ['gateway-fold-ring: Tab from the h1 did not reach the button']
    const cs = getComputedStyle(b)
    const ring = parseFloat(cs.outlineWidth) + parseFloat(cs.outlineOffset)
    const r = b.getBoundingClientRect()
    if (cs.outlineStyle === 'none') found.push('gateway-fold-ring: no focus ring')
    if (r.top - ring < -0.5 || r.left - ring < -0.5 || r.right + ring > window.innerWidth + 0.5)
      found.push(`gateway-fold-ring: the ring passes the window, top at ${(r.top - ring).toFixed(1)} px`)
    const bar = document.querySelector('.traffic-bar').getBoundingClientRect()
    if (wide && bar.height > 56) found.push(`gateway-fold-ring: the bar is ${Math.round(bar.height)} px high`)
    b.blur()
    return found
  }, page.viewportSize().width >= 960)
}

/** Design review: the off Message's link keeps its icon on the row of its last
 *  words. */
async function gatewaySettingsLink(page) {
  return page.evaluate(() => {
    const a = document.querySelector('#gateway-routes-message a')
    if (a === null) return ['gateway-settings-link: no link']
    const words = document.createTreeWalker(a, NodeFilter.SHOW_TEXT)
    let last = null
    for (let n = words.nextNode(); n !== null; n = words.nextNode())
      if (n.textContent.trim() !== '' && n.parentElement.closest('.visually-hidden') === null) last = n
    const range = document.createRange()
    range.selectNodeContents(last)
    const line = [...range.getClientRects()].filter((r) => r.width > 0).at(-1)
    const icon = a.querySelector('svg').getBoundingClientRect()
    const mid = icon.top + icon.height / 2
    return mid > line.top && mid < line.bottom && icon.left >= line.left
      ? []
      : [`gateway-settings-link: the icon (${Math.round(mid)} px) is off the row of the last words (${Math.round(line.top)} to ${Math.round(line.bottom)})`]
  })
}

/** Design review: a folded path's dot stands clearly nearer its own word than
 *  the item before it. */
async function gatewayFoldStates(page) {
  return page.evaluate(() => {
    const found = []
    for (const list of document.querySelectorAll('.gateway-fold-states')) {
      const items = [...list.children]
      for (let i = 1; i < items.length; i++) {
        const dot = items[i].querySelector('.shape').getBoundingClientRect()
        const before = items[i - 1].getBoundingClientRect()
        if (Math.abs(before.top - items[i].getBoundingClientRect().top) > 1) continue
        const range = document.createRange()
        range.setStartAfter(items[i].querySelector('.shape'))
        range.setEnd(items[i], items[i].childNodes.length)
        const word = [...range.getClientRects()].find((r) => r.width > 0)
        const own = word.left - dot.right
        const other = dot.left - before.right
        if (own + 4 > other)
          found.push(`gateway-fold-states: a dot is ${Math.round(own)} px from its word, ${Math.round(other)} px from the one before`)
      }
    }
    return found
  })
}

async function gatewayKeysTable(page, width) {
  const heads = await page.evaluate((w) => {
    const left = (e) => {
      if (e === null) return null
      const r = document.createRange()
      r.selectNodeContents(e)
      return r.getClientRects()[0]?.left ?? null
    }
    const th = left(document.querySelector('table.gateway-keys thead th'))
    const td = left(document.querySelector('table.gateway-keys tbody td'))
    if (th === null || td === null || Math.abs(th - td) <= 1) return []
    return [`gateway-keys: the Name head starts at ${th} px, its cell at ${td} px at ${w} px (SL123.14)`]
  }, width)
  const rest = await page.evaluate((w) => {
    const found = []
    const table = document.querySelector('table.gateway-keys')
    if (table === null) return ['gateway-keys: no table.gateway-keys']
    const box = table.parentElement
    const shown = (e) => e !== null && getComputedStyle(e).display !== 'none'
    const narrow = w < 720
    for (const n of [2, 3]) {
      const th = table.querySelector(`thead th:nth-child(${n})`)
      if (shown(th) === narrow)
        found.push(`gateway-keys: column ${n} ${narrow ? 'shown' : 'hidden'} at ${w} px (61 GK.3)`)
    }
    for (const line of table.querySelectorAll('tbody td:first-child .gateway-keys-created'))
      if (shown(line) !== narrow)
        found.push(`gateway-keys: the created line ${narrow ? 'hidden' : 'shown'} at ${w} px (61 GK.3)`)
    if (narrow) {
      if (table.scrollWidth > box.clientWidth)
        found.push(`gateway-keys: the table is ${table.scrollWidth} px, its box ${box.clientWidth} px (61 GK.14)`)
      const edge = box.getBoundingClientRect().right
      for (const b of table.querySelectorAll('tbody td:last-child button'))
        if (b.getBoundingClientRect().right > edge + 0.5)
          found.push('gateway-keys: a trash can passes the box (61 GK.14)')
      const confirm = table.querySelector('tr.confirm-row td')
      if (confirm !== null) {
        const t = table.getBoundingClientRect()
        const c = confirm.getBoundingClientRect()
        if (Math.abs(c.width - t.width) > 1.5)
          found.push(`gateway-keys: the confirm row is ${Math.round(c.width)} px, the table ${Math.round(t.width)} px (61 GK.3)`)
        const q = confirm.querySelector('[role="group"] p')
        if (q !== null && q.getBoundingClientRect().right > edge + 0.5)
          found.push('gateway-keys: the confirm question passes the box (61 GK.14)')
      }
    } else {
      for (const n of [2, 3])
        for (const td of table.querySelectorAll(`tbody tr:not(.confirm-row) td:nth-child(${n})`)) {
          const r = document.createRange()
          r.selectNodeContents(td)
          const lines = new Set([...r.getClientRects()].map((x) => Math.round(x.top)))
          if (lines.size > 1)
            found.push(`gateway-keys: cell ${n} wraps to ${lines.size} lines at ${w} px (61 GK.14)`)
        }
    }
    return found
  }, width)
  return [...heads, ...rest]
}

/** 61 GK.14: the one-time panel's key wraps inside the viewport, Copy beside
 *  or under it inside the viewport, and the panel does not scroll sideways. */
async function gatewayKeyPanel(page, width) {
  return page.evaluate((w) => {
    const found = []
    const span = document.getElementById('gateway-key-text')
    const copy = document.getElementById('gateway-key-copy')
    if (span === null || copy === null) return ['gateway-key-panel: no key or no Copy']
    if (span.textContent.length !== 77)
      found.push(`gateway-key-panel: the key is ${span.textContent.length} characters, not 77`)
    const vw = document.documentElement.clientWidth
    const s = span.getBoundingClientRect()
    const c = copy.getBoundingClientRect()
    if (s.right > vw + 0.5) found.push(`gateway-key-panel: the key ends at ${Math.round(s.right)} px, the viewport ${vw} px (61 GK.14)`)
    if (c.right > vw + 0.5 || c.left < -0.5) found.push(`gateway-key-panel: Copy at ${Math.round(c.left)} to ${Math.round(c.right)} px, the viewport ${vw} px (61 GK.14)`)
    const panel = document.getElementById('gateway-key-made')
    if (panel !== null && panel.scrollWidth > panel.clientWidth + 0.5)
      found.push(`gateway-key-panel: the panel is ${panel.scrollWidth} px wide in ${panel.clientWidth} px (61 GK.14)`)
    if (w <= 320 && s.height < 30)
      found.push(`gateway-key-panel: the key is on one line (${Math.round(s.height)} px) at ${w} px (61 GK.14)`)
    return found
  }, width)
}

/** Brief 69 DV.7, DV.10: every GPU row's memory line starts under its label's
 *  words: the line's content left (left plus padding-left) within 1 px of the
 *  row's span.gpu-label left, at every width. */
async function gpuMemoryIndent(page, width) {
  return page.evaluate((w) => {
    const found = []
    let seen = 0
    for (const li of document.querySelectorAll('ul.gpu-rows > li')) {
      const p = li.querySelector("p[id^='model-profile-gpu-memory-']")
      const span = li.querySelector('span.gpu-label')
      if (!p || !span) continue
      seen++
      const content = p.getBoundingClientRect().left + parseFloat(getComputedStyle(p).paddingLeft)
      const off = content - span.getBoundingClientRect().left
      if (Math.abs(off) > 1)
        found.push(`gpu-memory-indent: ${li.id || span.textContent} memory line starts ${off.toFixed(1)} px from its label's left at ${w} px (69 DV.7)`)
    }
    if (seen === 0) return ['gpu-memory-indent: no GPU memory line on the page (69 DV.10)']
    return found
  }, width)
}

/** Brief 87.25 (87c): the GPU layers field sits above the GPUs fieldset in the
 *  Common card: its top is above the fieldset's top. */
async function commonOrder(page, width) {
  return page.evaluate((w) => {
    const layers = document.querySelector(
      'section.card:has(h3#model-profile-card-common) [id^="model-profile-n-gpu-layers-control"]',
    )
    const gpus = document.getElementById('model-profile-gpu-devices')
    if (layers === null || gpus === null)
      return [`common-order: the GPU layers field or the GPUs fieldset is missing at ${w} px (87.25)`]
    if (layers.getBoundingClientRect().top >= gpus.getBoundingClientRect().top)
      return [`common-order: the GPU layers field is not above the GPUs fieldset at ${w} px (87.25)`]
    return []
  }, width)
}

/** Brief 87.25 (87c): after the GPU card's intro link, the Common card is
 *  expanded, the focus is on its first GPU checkbox and that checkbox is inside
 *  the viewport. */
async function gpuLinkFocus(page, width) {
  return page.evaluate((w) => {
    const found = []
    const toggle = document.querySelector('h3#model-profile-card-common button')
    if (toggle === null || toggle.getAttribute('aria-expanded') !== 'true')
      found.push(`gpu-link-focus: the Common card is not expanded at ${w} px (87.22)`)
    const first = document.querySelector('#model-profile-gpu-devices input[data-gpu-box]')
    if (first === null) return [...found, `gpu-link-focus: no GPU checkbox at ${w} px (87.22)`]
    if (document.activeElement !== first)
      found.push(`gpu-link-focus: the focus is not on the first GPU checkbox at ${w} px (87.22)`)
    const r = first.getBoundingClientRect()
    if (r.top < 0 || r.left < 0 || r.bottom > window.innerHeight || r.right > window.innerWidth)
      found.push(`gpu-link-focus: the first GPU checkbox is outside the viewport at ${w} px (87.22)`)
    return found
  }, width)
}

/** Brief 69 FG.4: from 720 px, with the page's text at 200 %, the GPU list is at
 *  least 45 % of its fieldset and nothing scrolls sideways. Below 720 px the
 *  grid is one column and it says nothing. */
async function fieldControlRoom(page, width) {
  if (width < 720) return []
  // The main pass keeps the stub's CSP (style-src 'self'): the size goes through
  // the CSSOM, which the policy does not refuse, never an inline <style>.
  await page.evaluate(() => document.documentElement.style.setProperty('font-size', '200%', 'important'))
  try {
    await sleep(TEXT_SETTLE_MS)
    return await page.evaluate((w) => {
      const out = []
      const field = document.querySelector('#model-profile-gpu-devices')
      const list = field?.querySelector('ul.gpu-rows')
      if (!field || !list) return ['field-control-room: the GPU list is missing (69 FG.4)']
      const fw = field.getBoundingClientRect().width
      const lw = list.getBoundingClientRect().width
      if (lw < fw * 0.45)
        out.push(`field-control-room: the GPU list is ${Math.round(lw)} px in a ${Math.round(fw)} px field at 200 % text, ${w} px window (69 FG.1)`)
      const sw = document.documentElement.scrollWidth
      if (sw > w) out.push(`field-control-room: the page scrolls sideways, ${sw} px in a ${w} px window at 200 % text (69 FG.1)`)
      return out
    }, width)
  } finally {
    await page.evaluate(() => document.documentElement.style.removeProperty('font-size'))
  }
}

/** Brief 67 DC.8: every GPU list box's centre within 1 px of its label span's
 *  first line centre (the span's top plus half its line height), at every width. */
async function gpuLabelCentres(page, width) {
  return page.evaluate((w) => {
    const found = []
    const boxes = document.querySelectorAll('ul.gpu-rows input[data-gpu-box]')
    if (boxes.length === 0) return ['gpu-label-centres: no GPU list box on the page (67 DC.8)']
    for (const b of boxes) {
      const span = b.closest('label')?.querySelector('span.gpu-label')
      if (!span) {
        found.push(`gpu-label-centres: ${b.id} has no span.gpu-label (67 DC.4, DC.8)`)
        continue
      }
      const lh = parseFloat(getComputedStyle(span).lineHeight)
      const line = Number.isNaN(lh) ? span.getBoundingClientRect().height : lh
      const first = span.getBoundingClientRect().top + line / 2
      const r = b.getBoundingClientRect()
      const off = r.top + r.height / 2 - first
      if (Math.abs(off) > 1)
        found.push(`gpu-label-centres: ${b.id} centre is ${off.toFixed(1)} px off its label's first line at ${w} px (67 DC.8)`)
    }
    return found
  }, width)
}

/** Brief 67 SC.9: the tile's reason is cut after three lines: its height at most
 *  three line heights plus 1 px, and more text than it paints (scrollHeight
 *  over clientHeight). */
async function tileFailureClamp(page, width) {
  return page.evaluate((w) => {
    const p = document.querySelector('li.tile p.tile-failure')
    if (!p) return ['tile-failure-clamp: the tile reason is missing (67 SC.9)']
    const found = []
    const lh = parseFloat(getComputedStyle(p).lineHeight)
    const line = Number.isNaN(lh) ? parseFloat(getComputedStyle(p).fontSize) * 1.2 : lh
    const h = p.getBoundingClientRect().height
    if (h > 3 * line + 1)
      found.push(`tile-failure-clamp: the reason is ${h.toFixed(1)} px tall, over 3 lines of ${line.toFixed(1)} px at ${w} px (67 SC.7, SC.9)`)
    if (p.scrollHeight <= p.clientHeight)
      found.push(`tile-failure-clamp: nothing is cut (scrollHeight ${p.scrollHeight} not over clientHeight ${p.clientHeight}) at ${w} px (67 SC.9)`)
    return found
  }, width)
}

/** Brief 67 SC.9: the instance page's reason sits at most 4 px under the state
 *  paragraph and at least 12 px above the element that follows it. */
async function instanceFailureGap(page, width) {
  return page.evaluate((w) => {
    const reason = document.querySelector('main p.instance-failure')
    const state = reason?.previousElementSibling
    const next = reason?.nextElementSibling
    if (!reason || !state || !next) return ['instance-failure-gap: the reason or its neighbours are missing (67 SC.9)']
    const found = []
    const above = reason.getBoundingClientRect().top - state.getBoundingClientRect().bottom
    const below = next.getBoundingClientRect().top - reason.getBoundingClientRect().bottom
    if (above > 4.5)
      found.push(`instance-failure-gap: the reason sits ${above.toFixed(1)} px under the state, over 4 px, at ${w} px (67 SC.6, SC.9)`)
    if (below < 11.5)
      found.push(`instance-failure-gap: the next element is ${below.toFixed(1)} px under the reason, under 12 px, at ${w} px (67 SC.6, SC.9)`)
    return found
  }, width)
}

/** Brief 67 BLs5e: the tile's reason is not cut: its scroll height at most its
 *  client height plus 1 px, so the whole engine line is shown. */
async function tileFailureWhole(page, width) {
  return page.evaluate((w) => {
    const p = document.querySelector('li.tile p.tile-failure')
    if (!p) return ['tile-failure-whole: the tile reason is missing (BLs5e)']
    if (p.scrollHeight > p.clientHeight + 1)
      return [`tile-failure-whole: the reason is cut (scrollHeight ${p.scrollHeight} over clientHeight ${p.clientHeight}) at ${w} px (BLs5e)`]
    return []
  }, width)
}

/** Brief 80 (80.2a): while the Stale state line shows, the state word and its dot
 *  on the two polled pages (Settings > Gateway's #settings-gateway-state, the
 *  instance page's .instance-state) draw in the sheet's inactive colour, --muted:
 *  the word by the `.muted` class the markup adds, the dot by the tokens the shape
 *  rules read (--success, --warning, --danger), which the state element's 80.2a
 *  rule overrides to --muted. The stopped and unknown states are natively muted,
 *  so they read --muted either way; what pins the rule is the instance page's
 *  running dot, muted only through the override. Gated on the stale line: away
 *  from it the state keeps its own colour, which is not what this probes. */
async function staleMuted(page, width) {
  return page.evaluate((w) => {
    const stale = document.querySelector('.stale-state[role="status"] p.notice')
    if (stale === null) return []
    const found = []
    // The sheet's inactive colour at this width and theme: a span that reads it.
    const ref = document.createElement('span')
    ref.style.color = 'var(--muted)'
    document.body.appendChild(ref)
    const muted = getComputedStyle(ref).color
    ref.remove()
    // The dot's painted colour: its fill when there is one, else its ring.
    const painted = (dot) => {
      const cs = getComputedStyle(dot)
      return cs.backgroundColor === 'rgba(0, 0, 0, 0)' ? cs.borderTopColor : cs.backgroundColor
    }
    const states = [
      ['gateway state', document.getElementById('settings-gateway-state')],
      ['instance state', document.querySelector('.instance-state')],
    ].filter(([, el]) => el !== null)
    if (states.length === 0)
      return [`stale-muted: no state element on the page at ${w} px (80.2a)`]
    for (const [name, el] of states) {
      const word = getComputedStyle(el).color
      if (word !== muted)
        found.push(`stale-muted: the ${name} word is ${word}, not the muted ${muted}, at ${w} px (80.2a)`)
      const dot = el.querySelector('.shape')
      if (dot === null) {
        found.push(`stale-muted: the ${name} has no dot at ${w} px (80.2a)`)
      } else {
        const colour = painted(dot)
        if (colour !== muted)
          found.push(`stale-muted: the ${name} dot is ${colour}, not the muted ${muted}, at ${w} px (80.2a)`)
      }
    }
    return found
  }, width)
}

/** Brief 80 (80.2b): the instance page's stale Notice stops stretching across the
 *  header and takes the hints' reading width: its box is at most
 *  min(16rem, 100vw - 16px) wide at 1280 px and at 320 px, matching the page's
 *  other small text. The sideways scroll the cap keeps away is the check's own
 *  sideways probe; this pins the box against the cap. */
async function instanceNotice(page, width) {
  return page.evaluate((w) => {
    const notice = document.querySelector('.instance-header > div[role="status"] .notice')
    if (notice === null) return []
    const cap = Math.min(
      16 * parseFloat(getComputedStyle(document.documentElement).fontSize),
      window.innerWidth - 16,
    )
    const box = notice.getBoundingClientRect()
    if (box.width > cap + 0.5)
      return [
        `instance-notice: the Notice is ${box.width.toFixed(1)} px wide, over the ${cap.toFixed(1)} px cap, at ${w} px (80.2b)`,
      ]
    return []
  }, width)
}

/** Brief 80 (80.4a): the "Changed elsewhere to ..." value reflows: no sideways
 *  scroll at any width, and at 320 px it wraps rather than runs on one line, so
 *  the <wbr> break hints (pinned in ElsewhereBreak80.test.tsx) and the
 *  overflow-wrap fallback keep a long value inside the page. The value's box is
 *  not measured per span: an inline span has no client box (clientWidth 0 in
 *  every engine) and its scrollWidth is not comparable across them (0 in
 *  Chromium, the content width in Firefox), so the page's own sideways scroll is
 *  the overflow signal that holds in all three. */
async function elsewhereWrap(page, width) {
  return page.evaluate((w) => {
    const found = []
    const spans = [...document.querySelectorAll('main p.field-elsewhere span.mono')]
    if (w === 320 && spans.length > 0) {
      const wrapped = spans.some((span) => {
        const range = document.createRange()
        range.selectNodeContents(span)
        const tops = new Set(
          [...range.getClientRects()].filter((r) => r.height > 0).map((r) => Math.round(r.top)),
        )
        return tops.size > 1
      })
      if (!wrapped)
        found.push(`elsewhere-wrap: the value did not wrap at ${w} px (80.4a)`)
    }
    if (document.documentElement.scrollWidth > document.documentElement.clientWidth)
      found.push(`elsewhere-wrap: the page scrolls sideways at ${w} px (80.4a)`)
    return found
  }, width)
}

/** Brief 80 (80.4b, ruled keep): the Browse button stays on its own line under
 *  its combobox at every width, not beside it: placed beside, it would shrink the
 *  combobox that fills the control column (DESIGN.md 1226). This pins the Browse
 *  under the box and on the same left, in every picker the Assets card shows with
 *  a combobox. */
async function browseUnder(page, width) {
  return page.evaluate(
    ([w, browse]) => {
      const found = []
      let checked = 0
      for (const picker of document.querySelectorAll('main .source-picker')) {
        const combo = picker.querySelector('input[role="combobox"]')
        const btn = [...picker.querySelectorAll('button')].find((b) =>
          b.textContent.trim().startsWith(browse),
        )
        if (combo === null || btn === null) continue
        const cr = combo.getBoundingClientRect()
        const br = btn.getBoundingClientRect()
        if (cr.height === 0 || br.height === 0) continue
        checked++
        if (br.top < cr.bottom - 1)
          found.push(`browse-under: the Browse button sits beside the combobox at ${w} px (80.4b)`)
        else if (Math.abs(br.left - cr.left) > 2)
          found.push(`browse-under: the Browse button is off the combobox's left at ${w} px (80.4b)`)
      }
      if (checked === 0)
        found.push(`browse-under: no picker with a combobox and Browse at ${w} px (80.4b)`)
      return found
    },
    [width, S['file-browse']],
  )
}

/** Brief 87, slice 87a (87.8): the Placement column and its in-cell copy, by
 *  width. From 640 px the column shows and the copy does not; below it the
 *  reverse. At 320 px the first cell's link is at most four lines, the context
 *  part is one line, and no line of the cell starts with a middle dot. */
async function placementStacked(page, width) {
  return page.evaluate(({ narrow, width }) => {
    const found = []
    const table = document.querySelector('main table.instance-profile-models')
    if (table === null) return ['placement: no models table (87.8)']
    const row = [...table.tBodies[0].rows].find(
      (r) => r.cells[0].querySelector('.placement-inline') !== null,
    )
    if (row === undefined) return ['placement: no row holds the in-cell copy (87.4)']
    const shown = (el) => el.getClientRects().length > 0
    // 87.7 at both widths: the dot and the next part's first letter on one
    // line keep a gap of at least 0.15 x the next part's font size, on the
    // copy the width shows. A dot at a line's end has no next letter on its
    // line, so it is not measured. At the wide width, where all parts share
    // one line, the row must measure at least one such pair.
    const dotGaps = (host, wide) => {
      let measured = 0
      const firstText = (el) =>
        [...el.childNodes].find((n) => n.nodeType === Node.TEXT_NODE && n.data !== '') ?? null
      const dotNodes = [...host.querySelectorAll('[aria-hidden="true"]')]
      const partNodes = [...host.querySelectorAll('.placement-part')]
      dotNodes.forEach((dot, i) => {
        const dotText = firstText(dot)
        const nextPart = partNodes[i + 1]
        const nextText = nextPart ? firstText(nextPart) : null
        if (dotText === null || nextText === null) return
        const at = dotText.data.indexOf('\u00b7')
        if (at < 0) return
        const dotRange = document.createRange()
        dotRange.setStart(dotText, at)
        dotRange.setEnd(dotText, at + 1)
        const nextRange = document.createRange()
        nextRange.setStart(nextText, 0)
        nextRange.setEnd(nextText, 1)
        const d = dotRange.getBoundingClientRect()
        const n = nextRange.getBoundingClientRect()
        if (Math.abs(d.top - n.top) > 2) return
        measured += 1
        const gap = n.left - d.right
        const fontSize = parseFloat(getComputedStyle(nextPart).fontSize)
        if (gap < 0.15 * fontSize) {
          found.push(
            `placement: the gap after the dot at ${width} px is ${gap.toFixed(1)} px, under 0.15 x the ${fontSize} px font (87.7)`,
          )
        }
      })
      // Only a host whose parts all share one line must measure a pair: a
      // wrapped list has no same-line pair, so it has nothing to count.
      const oneLine =
        partNodes.length >= 2 &&
        partNodes.every(
          (p) => Math.abs(p.getBoundingClientRect().top - partNodes[0].getBoundingClientRect().top) <= 2,
        )
      if (wide && oneLine && measured === 0) {
        found.push(`placement: no dot gap measured at ${width} px (87.7)`)
      }
    }
    const cell = row.cells[2]
    const copy = row.cells[0].querySelector('.placement-inline')
    if (narrow) {
      if (shown(cell)) found.push('placement: the Placement cell shows below 640 px (90.12)')
      if (!shown(copy)) found.push('placement: the in-cell copy is hidden below 640 px (90.12)')
    } else {
      if (!shown(cell)) found.push('placement: the Placement cell is hidden from 640 px (90.12)')
      if (shown(copy)) found.push('placement: the in-cell copy shows from 640 px (90.12)')
      dotGaps(cell, true)
      return found
    }
    const style = getComputedStyle(copy)
    const line = parseFloat(style.lineHeight) || parseFloat(style.fontSize) * 1.2
    const link = row.cells[0].querySelector('a')
    if (link.getBoundingClientRect().height / line > 5.5) {
      found.push('placement: the name link takes more than 5 lines at 320 px (87.8, 96.10)')
    }
    const ctx = [...copy.querySelectorAll('.placement-part')].find((p) =>
      (p.textContent ?? '').startsWith('ctx '),
    )
    if (ctx === undefined) {
      found.push('placement: no ctx part in the in-cell copy (87.7)')
    } else if (ctx.getBoundingClientRect().height / line > 1.5) {
      found.push('placement: the ctx part wraps at 320 px (87.8)')
    }
    const left = copy.getBoundingClientRect().left
    for (const dot of copy.querySelectorAll('[aria-hidden="true"]')) {
      if (dot.getBoundingClientRect().left <= left + 1) {
        found.push('placement: a line of the cell starts with a middle dot (87.8)')
      }
    }
    dotGaps(copy, false)
    return found
  }, { narrow: width < FOLD_MAX, width })
}

/** Brief 87, slice 87a (87.8), as 90.12 moves the fold: the words of one model
 *  row's Placement, as the width shows them: the Placement cell from 640 px, the
 *  in-cell copy below it.
 *  `rowText` finds the row, `want` are the parts it must hold. The state's
 *  expect marks the row by its first cell, which shows at both widths. */
async function placementTexts(page, width, rowText, want) {
  const found = await page.evaluate(
    ({ narrow, rowText, want }) => {
      const table = document.querySelector('main table.instance-profile-models')
      if (table === null) return ['placement: no models table (87.8)']
      const row = [...table.tBodies[0].rows].find((r) =>
        (r.cells[0].textContent ?? '').includes(rowText),
      )
      if (row === undefined) return [`placement: no row holds "${rowText}" (87.8)`]
      const cell = narrow
        ? row.cells[0].querySelector('.placement-inline')
        : row.cells[2]
      const text = cell?.textContent ?? ''
      return want
        .filter((part) => !text.includes(part))
        .map((part) => `placement: "${part}" missing from the cell at ${narrow ? 'the in-cell copy' : 'the Placement cell'} (87.8)`)
    },
    { narrow: width < FOLD_MAX, rowText, want },
  )
  return found
}

/** The default placement row of `instance-profile-placement` (86.6). */
function placementDefault(page, width) {
  return placementTexts(page, width, 'Qwen3-27B', [
    S['instance-profile-placement-ctx'].replace('{0}', '4096'),
    'CUDA0, ROCm0',
    S['instance-profile-placement-more-one'],
  ])
}

/** The long placement row of `instance-profile-placement-long` (87.8). */
function placementLong(page, width) {
  return placementTexts(page, width, 'Qwen3.6 35B A3B', ['ctx 4096', 'CUDA0, CUDA1, CUDA2'])
}

// Brief 93 (93.6, 93.7): the Used by table below 640 px. The page-level
// no-sideways-scroll check is the harness's own, run for every state; this
// probe checks the table inside its section: its scrollWidth against the
// section's clientWidth. The Instance profile column is hidden and each
// configuration's line shows its profile's link instead.
async function modelProfileUsedByNarrow(page, width) {
  const wide = await page.evaluate((w) => {
    const out = []
    const table = document.querySelector('main table.used-by')
    if (table === null) return ['no Used by table (93.2)']
    const tb = table.getBoundingClientRect()
    // 114 S114.4: 24 px or more under the table to the next element; at 1280 px its right edge is the first card's.
    const next = table.nextElementSibling
    if (next !== null && next.getBoundingClientRect().top - tb.bottom < 23) out.push(`${(next.getBoundingClientRect().top - tb.bottom).toFixed(1)} px under the Used by table, wanted 24 or more (S114.4)`)
    if (w >= 1280) {
      const card = document.querySelector('main section.card, main details.card, main .card')
      if (card !== null && Math.abs(card.getBoundingClientRect().right - tb.right) > 1) out.push(`the Used by table's right edge is ${tb.right.toFixed(0)} px, the first card's ${card.getBoundingClientRect().right.toFixed(0)} px (S114.4)`)
    }
    if (w <= 320) {
      const box = table.parentElement
      if (box !== null && Math.abs(tb.width - box.clientWidth) > 1) out.push(`the Used by table is ${tb.width.toFixed(0)} px, the column ${box.clientWidth} px (S114.4)`)
    }
    return out
  }, width)
  if (width >= 640) return wide
  return wide.concat(await page.evaluate(() => {
    const out = []
    const table = document.querySelector('main table.used-by')
    if (table === null) return ['no Used by table (93.2)']
    const box = table.parentElement
    const room = box === null ? 0 : box.clientWidth
    if (table.scrollWidth > room) {
      out.push(`the Used by table is ${table.scrollWidth} px, its box ${room} px (93.7)`)
    }
    const shown = (el) =>
      el !== null && el !== undefined && getComputedStyle(el).display !== 'none' && el.getClientRects().length > 0
    const row = table.tBodies[0]?.rows[0]
    if (row === undefined) return ['no configuration row (93.2)']
    if (shown(row.cells[1])) out.push('the Instance profile column shows below 640 px (93.6)')
    if (!shown(row.cells[0].querySelector('.used-by-inline'))) {
      out.push('the Instance profile line is hidden below 640 px (93.6)')
    }
    return out
  }))
}

/** Brief 90, slice 90b (90.16): the fold of the Models table at 639, 640 and 480
 *  px, the viewport set here and the matrix's own restored after. Below 640 px the
 *  Model and Placement columns are hidden (their heads and cells, out of the
 *  accessibility tree) and the first cell shows the Model line and the placement
 *  line; from 640 px the columns show and the in-cell lines do not. The table is
 *  no wider than its box at each width, and the narrow words are read by
 *  `instanceProfileModelsNarrow` (no break inside a word at 480 px). Run once, at
 *  the matrix's 1280 px light state, since it sets its own widths. */
async function instanceProfileModelsFold(page, width) {
  if (width !== 1280) return []
  const before = page.viewportSize()
  const found = []
  try {
    for (const w of [639, 640, 480]) {
      await page.setViewportSize({ width: w, height: HEIGHT })
      const here = await page.evaluate(({ fold }) => {
        const out = []
        const table = document.querySelector('main table.instance-profile-models')
        if (table === null) return ['no models table (90.16)']
        const shown = (el) =>
          el !== null && el !== undefined && getComputedStyle(el).display !== 'none' && el.getClientRects().length > 0
        const below = window.innerWidth < fold
        const row = table.tBodies[0].rows[0]
        const heads = table.tHead.rows[0].cells
        const cells = row.cells
        const modelLine = cells[0].querySelector('.model-inline')
        const placeLine = cells[0].querySelector('.placement-inline')
        const columns = [shown(heads[1]), shown(cells[1]), shown(heads[2]), shown(cells[2])]
        if (below) {
          if (columns.some((c) => c)) out.push('the Model and Placement columns show below 640 px (90.12)')
          if (!shown(modelLine)) out.push('the Model line is hidden below 640 px (90.12)')
          if (!shown(placeLine)) out.push('the placement line is hidden below 640 px (90.12)')
        } else {
          if (!columns.every((c) => c)) out.push('a Model or Placement column is hidden from 640 px (90.12)')
          if (shown(modelLine) || shown(placeLine)) out.push('an in-cell line shows from 640 px (90.12)')
        }
        const box = table.parentElement
        if (box !== null && table.scrollWidth > box.clientWidth) {
          out.push(`the table is ${table.scrollWidth} px, its box ${box.clientWidth} px (90.16)`)
        }
        return out
      }, { fold: FOLD_MAX })
      found.push(...here.map((m) => `${w} px: ${m}`))
      found.push(...(await instanceProfileModelsNarrow(page, w)).map((m) => `${w} px: ${m}`))
    }
  } finally {
    if (before) await page.setViewportSize({ width: before.width, height: before.height })
  }
  return found
}

/** Brief 87, 87d (87.31): the copy settings panel of the entry page is a box
 *  (a radius, a shadow and a background), its select is at least 256 px wide
 *  in a wide window and fills the content width in a narrow one, and the panel
 *  does not scroll sideways. The panel is open when this runs (the state's
 *  `opens`). */
async function copyPanelBox(page, width) {
  return page.evaluate((w) => {
    const found = []
    const panel = document.querySelector('.entry-copy-panel')
    if (panel === null) return ['copy-panel-box: no copy panel on the entry page (87.31)']
    const cs = getComputedStyle(panel)
    if (cs.borderRadius === 'none' || cs.boxShadow === 'none')
      found.push(`copy-panel-box: the panel has no radius or shadow (${cs.borderRadius}, ${cs.boxShadow}) at ${w} px (87.31)`)
    if (cs.backgroundColor === 'transparent' || cs.backgroundColor === 'rgba(0, 0, 0, 0)')
      found.push(`copy-panel-box: the panel has a transparent background at ${w} px (87.31)`)
    const select = panel.querySelector('select')
    if (select === null) return [...found, `copy-panel-box: no select in the panel at ${w} px (87.31)`]
    const sw = select.getBoundingClientRect().width
    const inner = panel.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight)
    if (w > 320 && sw < 256 - 0.5)
      found.push(`copy-panel-box: the select is ${Math.round(sw)} px at ${w} px, under 256 px (87.31)`)
    if (w <= 320 && (sw < inner - 1 || sw > inner + 0.5))
      found.push(`copy-panel-box: the select is ${Math.round(sw)} px in a ${Math.round(inner)} px content box at ${w} px (87.31)`)
    if (panel.scrollWidth > panel.clientWidth + 0.5)
      found.push(`copy-panel-box: the panel is ${panel.scrollWidth} px wide in ${panel.clientWidth} px at ${w} px (87.31)`)
    return found
  }, width)
}

// Brief 91 (91.1, 91.5, 91.7): the name field is in the viewport, at 320 px not
// under the sticky Save bar, the warning's words stay in its box, and the page
// does not scroll sideways. The field is found by its label.
async function instanceProfileEntryNameField(page, width) {
  return page.evaluate(
    ({ label, warningHead, width }) => {
      const found = []
      const field = [...document.querySelectorAll('main input')].find((i) =>
        [...(i.labels ?? [])].some((l) => (l.textContent ?? '').trim() === label),
      )
      if (field === undefined) return [`entry name: no field labelled "${label}"`]
      const r = field.getBoundingClientRect()
      const vw = document.documentElement.clientWidth
      if (r.left < 0 || r.right > vw) {
        found.push(`entry name: the field sits outside the viewport (${Math.round(r.left)} to ${Math.round(r.right)} of ${vw})`)
      }
      const bar = document.querySelector('main .save-bar')
      if (width === 320 && bar !== null) {
        const b = bar.getBoundingClientRect()
        if (r.bottom > b.top && r.top < b.bottom) found.push('entry name: the field is under the Save bar at 320 px')
      }
      const warning = [...document.querySelectorAll('main p')].find(
        (p) => warningHead !== '' && (p.textContent ?? '').includes(warningHead),
      )
      if (warning !== undefined && warning.scrollWidth > warning.clientWidth + 1) {
        found.push('entry name: the warning is wider than its box')
      }
      if (document.documentElement.scrollWidth > vw + 1) found.push('entry name: the page scrolls sideways')
      return found
    },
    {
      label: S['instance-profile-shadow-name'],
      warningHead: S['instance-profile-entry-name-warning']?.split('{0}')[0]?.trim() ?? '',
      width,
    },
  )
}

/** Brief 110 (RR110.10): the rename question's group and its two buttons lie inside the
 *  viewport and no sideways scroll; each button is at least 40 px tall. */
async function instanceProfileEntryRenameAsk(page) {
  return page.evaluate(() => {
    const found = []
    const vw = document.documentElement.clientWidth
    const vh = document.documentElement.clientHeight
    const group = document.querySelector('main .confirm-group')
    if (group === null) return ['rename ask: no confirm group']
    for (const [what, el] of [
      ['the group', group],
      ...[...group.querySelectorAll('button')].map((b) => [`the button "${(b.textContent ?? '').trim()}"`, b]),
    ]) {
      const r = el.getBoundingClientRect()
      if (r.left < 0 || r.right > vw + 1) found.push(`rename ask: ${what} sits outside the width (${Math.round(r.left)} to ${Math.round(r.right)} of ${vw})`)
      if (r.top < 0 || r.bottom > vh + 1) found.push(`rename ask: ${what} sits outside the height (${Math.round(r.top)} to ${Math.round(r.bottom)} of ${vh})`)
      if (what.startsWith('the button') && r.height < 40) found.push(`rename ask: ${what} is ${Math.round(r.height)} px tall`)
    }
    if (document.documentElement.scrollWidth > vw + 1) found.push('rename ask: the page scrolls sideways')
    return found
  })
}

/** Brief 103 (103.2, 103.10, 103.11): the `ple` textarea grows with its text, from two rows
 *  up to eight and then scrolls inside itself; it never scrolls sideways; Browse sits beside
 *  it at every width (112 SA112.10: under it, 8 px below, at its own width); both are at least 40 px tall. Element boxes only, line height from the computed style. */
async function pleField(page, width) {
  return page.evaluate(
    ([w, browse, mmprojLabel]) => {
      const el = document.getElementById('model-profile-ple-control')
      if (!el) return [`ple field: no textarea#model-profile-ple-control at ${w} px (103.11)`]
      const row = el.closest('.field-control')
      const btn = row && [...row.querySelectorAll('button')].find((b) => b.textContent.trim().startsWith(browse))
      if (!btn) return [`ple field: no Browse button in the field's row at ${w} px (103.6)`]
      const found = []
      const cs = getComputedStyle(el)
      const line = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.2
      const er = el.getBoundingClientRect()
      const br = btn.getBoundingClientRect()
      const scrolls = el.scrollHeight > el.clientHeight + 2
      if (el.scrollWidth > el.clientWidth + 1)
        found.push(`ple field: the textarea scrolls sideways at ${w} px (103.10)`)
      // 103.2 (the designer's advice): an unstyled field fails loudly: it grows with its text
      // (field-sizing content) and is capped (max-height not none).
      if (cs.getPropertyValue('field-sizing') !== 'content')
        found.push(`ple field: field-sizing is "${cs.getPropertyValue('field-sizing')}", wanted content at ${w} px (103.2)`)
      if (cs.maxHeight === 'none')
        found.push(`ple field: max-height is none at ${w} px (103.2)`)
      if (er.height < 2 * line - 1)
        found.push(`ple field: ${er.height.toFixed(0)} px, under two rows at ${w} px (103.2)`)
      if (er.height > 8 * line + 1)
        found.push(`ple field: ${er.height.toFixed(0)} px, over eight rows at ${w} px (103.2)`)
      if (scrolls && er.height < 8 * line - 1)
        found.push(`ple field: scrolls at ${er.height.toFixed(0)} px, before eight rows, at ${w} px (103.2)`)
      if (br.height < 40 || er.height < 40)
        found.push(`ple field: textarea or Browse under 40 px tall at ${w} px (103.10)`)
      // 112 SA112.10: at every width Browse sits under the textarea, 8 px below, at its own width
      // (the MMProj Browse's), left-aligned; the textarea takes the row's full width.
      const mmField = [...document.querySelectorAll('.field')].find((f) => f.querySelector('label')?.textContent.trim() === mmprojLabel)
      const mm = mmField && [...mmField.querySelectorAll('button')].find((b) => b.textContent.trim().startsWith(browse))
      if (Math.abs(br.top - (er.bottom + 8)) > 1)
        found.push(`ple field: Browse's top is ${(br.top - er.bottom).toFixed(1)} px under the textarea, wanted 8 at ${w} px (SA112.10)`)
      if (Math.abs(br.left - er.left) > 1)
        found.push(`ple field: Browse's left is ${(br.left - er.left).toFixed(1)} px off the textarea's at ${w} px (SA112.10)`)
      const rowWidth = row.getBoundingClientRect().width
      if (Math.abs(er.width - rowWidth) > 1)
        found.push(`ple field: the textarea is ${er.width.toFixed(0)} px, not the row's ${rowWidth.toFixed(0)} px at ${w} px (SA112.10)`)
      if (mm && Math.abs(br.width - mm.getBoundingClientRect().width) > 1)
        found.push(`ple field: Browse is ${br.width.toFixed(0)} px, the MMProj Browse ${mm.getBoundingClientRect().width.toFixed(0)} px at ${w} px (SA112.10)`)
      if (btn.scrollWidth > btn.clientWidth)
        found.push(`ple field: the word on Browse overflows its box at ${w} px (SA112.10)`)
      return found
    },
    [width, S['file-browse'], S['model-profile-mmproj-file'] ?? 'MMProj file'],
  )
}

/** Brief 121 NB8b (MP121.6, .7): the parts of a model profile page. `state.partOrder` lists the part h2s,
 *  top to bottom; each part is the section its h2 names and holds its own cards; `state.cardOrder` names the
 *  first cards of a page with no part headings. No sideways scroll. */
async function modelProfileParts(page, width, state) {
  return page.evaluate(
    ([w, order, cards]) => {
      const found = []
      const word = (el) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
      const h2s = [...document.querySelectorAll('main section[aria-labelledby] > h2, main section[aria-labelledby] h2')].filter(
        (h) => order.includes(word(h)),
      )
      const names = h2s.map(word)
      if (names.join('|') !== order.join('|'))
        found.push(`parts: the h2s read [${names.join(', ')}], wanted [${order.join(', ')}] at ${w} px (MP121.6)`)
      let last = -Infinity
      for (const h of h2s) {
        const top = h.getBoundingClientRect().top + window.scrollY
        if (top < last) found.push(`parts: "${word(h)}" is above the part before it at ${w} px (MP121.6)`)
        last = top
        const section = h.closest('section[aria-labelledby]')
        if (section?.getAttribute('aria-labelledby') !== h.id)
          found.push(`parts: the section of "${word(h)}" is not named by its h2 at ${w} px (MP121.6)`)
        if (word(h) === 'Every engine' && !section?.querySelector('h3'))
          found.push(`parts: Every engine holds no card at ${w} px (MP121.7)`)
      }
      if (cards.length > 0) {
        const titles = [...document.querySelectorAll('main section.card h3')].map(word)
        if (titles.slice(0, cards.length).join('|') !== cards.join('|'))
          found.push(`parts: the first cards read [${titles.slice(0, cards.length).join(', ')}], wanted [${cards.join(', ')}] at ${w} px (MP121.6)`)
      }
      if (document.documentElement.scrollWidth > window.innerWidth + 1)
        found.push(`parts: the page scrolls sideways at ${w} px (MP121.6)`)
      return found
    },
    [width, state.partOrder ?? [], state.cardOrder ?? []],
  )
}

/** Brief 121 NB8c (review): the icon of a verb with words is centred on the button within 1 px and `--space-2`
 *  before the words. Runs in the page, on the button that reads `words`. */
function iconBesideWords(words) {
  const button = [...document.querySelectorAll('main button')].find((b) => b.textContent.trim() === words)
  const icon = button?.querySelector('.icon')
  const text = button && [...button.childNodes].find((n) => n.nodeType === 3 && n.data.trim())
  if (!icon || !text) return [`icon: no "${words}" with an icon and words`]
  const probe = document.createElement('div')
  probe.style.cssText = 'position:absolute;visibility:hidden;width:var(--space-2)'
  document.body.appendChild(probe)
  const space = probe.getBoundingClientRect().width
  probe.remove()
  const range = document.createRange()
  range.selectNodeContents(text)
  const i = icon.getBoundingClientRect()
  const b = button.getBoundingClientRect()
  const off = (i.top + i.bottom) / 2 - (b.top + b.bottom) / 2
  const gap = range.getBoundingClientRect().left - i.right
  const found = []
  if (Math.abs(off) > 1) found.push(`icon: "${words}" draws its icon ${off.toFixed(1)} px off the button's centre`)
  if (Math.abs(gap - space) > 1) found.push(`icon: "${words}" has ${gap.toFixed(1)} px between icon and words, not ${space}`)
  return found
}

/** Brief 121 NB8c (MP121.12): the Engines row. At 1280 px the label, the chip and Add to Strata stand on
 *  one line, their centres within 1 px, and the button `--space-3` after the last chip; no sideways scroll. */
async function modelProfileEnginesRow(page, width) {
  const icon = await page.evaluate(iconBesideWords, 'Add to Strata')
  const row = await page.evaluate((w) => {
    const found = []
    const word = (el) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
    const list = document.querySelector('main ul.chips[aria-labelledby]')
    const label = list && document.getElementById(list.getAttribute('aria-labelledby'))
    const add = [...document.querySelectorAll('main button')].find((b) => word(b) === 'Add to Strata')
    if (!list || !label || !add) return [`engines row: no labelled chip list or no Add to Strata at ${w} px (MP121.12)`]
    if (word(label) !== 'Engines') found.push(`engines row: the label reads "${word(label)}" at ${w} px (MP121.12)`)
    const chips = [...list.querySelectorAll(':scope > li')].map((li) => li.getBoundingClientRect())
    const button = add.getBoundingClientRect()
    if (w >= 1280) {
      const middle = (r) => (r.top + r.bottom) / 2
      const centres = [label.getBoundingClientRect(), chips[0], button].map(middle)
      if (Math.max(...centres) - Math.min(...centres) > 1)
        found.push(`engines row: label, chip and button centres read ${centres.map(Math.round).join(', ')} at ${w} px (MP121.12)`)
      const probe = document.createElement('div')
      probe.style.cssText = 'position:absolute;visibility:hidden;width:var(--space-3)'
      document.body.appendChild(probe)
      const space = probe.getBoundingClientRect().width
      probe.remove()
      const gap = button.left - chips[chips.length - 1].right
      if (Math.abs(gap - space) > 1) found.push(`engines row: ${gap} px between the chip and Add to Strata, not ${space} (MP121.12)`)
    } else {
      // Wrapped under the label, the button starts where the label does.
      const start = button.left - label.getBoundingClientRect().left
      if (button.top >= chips[0].bottom && Math.abs(start) > 1)
        found.push(`engines row: Add to Strata wraps ${start} px right of the label at ${w} px (MP121.12)`)
    }
    if (document.documentElement.scrollWidth > window.innerWidth + 1)
      found.push(`engines row: the page scrolls sideways at ${w} px (MP121.12)`)
    return found
  }, width)
  return [...icon, ...row]
}

/** Brief 121 NB8c (MP121.14): each engine part's Remove button. At 1280 px its centre is on the h2's and its
 *  right edge on the part's, within 1 px; 40 px high at every width; no sideways scroll. */
async function modelProfileRemoveButtons(page, width) {
  const icons = []
  for (const engine of ['llama.cpp', 'Strata']) icons.push(...(await page.evaluate(iconBesideWords, `Remove from ${engine}`)))
  const rows = await page.evaluate((w) => {
    const found = []
    const word = (el) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
    for (const engine of ['llama.cpp', 'Strata']) {
      const h2 = [...document.querySelectorAll('main section[aria-labelledby] h2')].find((h) => word(h) === engine)
      const section = h2?.closest('section[aria-labelledby]')
      const button = section && [...section.querySelectorAll('button')].find((b) => word(b) === `Remove from ${engine}`)
      if (!button) {
        found.push(`remove: no Remove from ${engine} in its part at ${w} px (MP121.14)`)
        continue
      }
      const b = button.getBoundingClientRect()
      const h = h2.getBoundingClientRect()
      if (b.height < 40) found.push(`remove: Remove from ${engine} is ${b.height} px high at ${w} px (MP121.14)`)
      if (w >= 1280) {
        const off = (b.top + b.bottom) / 2 - (h.top + h.bottom) / 2
        if (Math.abs(off) > 1) found.push(`remove: Remove from ${engine} is ${off} px off its heading's centre (MP121.14)`)
        const edge = section.getBoundingClientRect().right - b.right
        if (Math.abs(edge) > 1) found.push(`remove: Remove from ${engine} ends ${edge} px short of its part's right edge (MP121.14)`)
      }
    }
    if (document.documentElement.scrollWidth > window.innerWidth + 1)
      found.push(`remove: the page scrolls sideways at ${w} px (MP121.14)`)
    return found
  }, width)
  return [...icons, ...rows]
}

/** Brief 116 (CL116.3 to CL116.5): the unknown-architecture notice is right after the summary line, inside a
 *  status wrapper; its architecture span wraps inside itself and the page has no sideways scroll. */
async function archUnknownNotice(page, width) {
  return page.evaluate((w) => {
    const found = []
    const assets = document.getElementById('model-profile-card-assets')?.closest('section')
    const wrapper = assets?.previousElementSibling
    if (!wrapper || wrapper.getAttribute('role') !== 'status') return [`arch notice: no status wrapper right above the Assets card at ${w} px (CL116.4)`]
    const notice = wrapper.querySelector('div.notice')
    if (!notice) return [`arch notice: no div.notice in the status wrapper at ${w} px (CL116.3)`]
    const mono = notice.querySelector('span.mono')
    if (!mono) found.push(`arch notice: no span.mono at ${w} px (CL116.3)`)
    else {
      // An inline span has no clientWidth: every line box of the span ends within its paragraph's right edge.
      const edge = mono.closest('p').getBoundingClientRect().right + 1
      if ([...mono.getClientRects()].some((q) => q.right > edge)) found.push(`arch notice: the architecture name overflows its paragraph at ${w} px (CL116.5)`)
    }
    if (document.documentElement.scrollWidth > window.innerWidth + 1) found.push(`arch notice: the page scrolls sideways at ${w} px (CL116.5)`)
    const space = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--space-3'))
    const gap = assets.getBoundingClientRect().top - notice.getBoundingClientRect().bottom
    if (Math.abs(gap - space) > 1) found.push(`arch notice: ${gap.toFixed(1)} px from the notice to the Assets card, wanted --space-3 at ${w} px (MP121.20)`)
    return found
  }, width)
}

/** AR122.2: the architecture name's line boxes end within the muted line, and no sideways scroll. */
async function entryArchUnknownLine(page, width) {
  return page.evaluate((w) => {
    const found = []
    const line = document.querySelector('#instance-profile-entry-summary + p.muted')
    const mono = line?.querySelector('span.mono')
    if (!mono) return [`entry arch: no span.mono in the line under the summary at ${w} px (AR122.2)`]
    const edge = line.getBoundingClientRect().right + 1
    if ([...mono.getClientRects()].some((q) => q.right > edge)) found.push(`entry arch: the architecture name overflows its paragraph at ${w} px (AR122.2)`)
    if (document.documentElement.scrollWidth > window.innerWidth + 1) found.push(`entry arch: the page scrolls sideways at ${w} px (AR122.2)`)
    return found
  }, width)
}

/** MP121.18 (WCAG 2.4.11): the focused field, its clash line and error, ends above the Save bar. */
async function focusedFieldAboveSaveBar(page, width) {
  return page.evaluate((w) => {
    const field = document.activeElement?.closest('.field')
    const bar = document.querySelector('.save-bar')
    if (!field || !bar) return [`clash focus: the focus is in no field, or there is no Save bar, at ${w} px (MP121.18)`]
    const bottom = field.getBoundingClientRect().bottom
    const top = bar.getBoundingClientRect().top
    return bottom > top + 0.5 ? [`clash focus: the focused field ends at ${bottom.toFixed(1)}, under the Save bar at ${top.toFixed(1)}, at ${w} px (MP121.18)`] : []
  }, width)
}

/** Brief 116 (CL116.7): the outside-catalog notice lists three titles, one of them holding a comma, whole. */
async function outsideCatalogItems3(page, width) {
  const found = await prepareCardGeometry(page, width)
  const extra = await page.evaluate((w) => {
    const out = []
    const items = [...document.querySelectorAll('main .strata-prepare div.notice li')].map((li) => li.textContent)
    if (items.length !== 3) out.push(`outside catalog: ${items.length} items in the notice, wanted 3 at ${w} px (CL116.7)`)
    else if (!items.includes('Qwen3.6 27B, Unsloth UD-Q8_K_XL')) out.push(`outside catalog: the title with a comma is not one item at ${w} px (CL116.7)`)
    for (const li of document.querySelectorAll('main .strata-prepare div.notice li')) {
      if (getComputedStyle(li).listStyleType !== 'disc') { out.push(`outside catalog: an item's list-style-type is ${getComputedStyle(li).listStyleType}, wanted disc at ${w} px (CL116.7)`); break }
    }
    if (document.documentElement.scrollWidth > window.innerWidth + 1) out.push(`outside catalog: the page scrolls sideways at ${w} px (CL116.9)`)
    return out
  }, width)
  return found.concat(extra)
}

/** Brief 116 (CL116.8): with no catalog the notice holds no list. */
async function outsideCatalogNone(page, width) {
  const found = await prepareCardGeometry(page, width)
  const extra = await page.evaluate((w) => {
    const out = []
    const notice = document.querySelector('main .strata-prepare div.notice')
    if (!notice) return [`outside catalog: no notice at ${w} px (CL116.8)`]
    if (notice.querySelector('ul')) out.push(`outside catalog: a list in the notice with no catalog at ${w} px (CL116.8)`)
    return out
  }, width)
  return found.concat(extra)
}

/** Brief 112 (SA112.1, SA112.3): the add form's last element child is its .save-actions row, whose
 *  Cancel is at least 40 px tall and sits --space-3 (12 px) under the item above it. */
async function addFormCancel(page, width) {
  return page.evaluate(([w, names, cancelText, readAgain]) => {
    const form = document.querySelector('main form')
    if (!form) return [`add form: missing at ${w} px (112)`]
    const row = form.querySelector('.save-actions')
    if (!row || form.lastElementChild !== row) return [`add form: the .save-actions row is not the last child at ${w} px (SA112.1)`]
    const found = []
    // 113 RA113.7: Cancel is the row's last button, and the row holds no other button than the branch's own
    // (Read again in the names-failed branch, none in add-none).
    const buttons = [...row.querySelectorAll('button')]
    const own = form.textContent.includes(names) ? 1 : 0
    const cancel = buttons[buttons.length - 1]
    if (!cancel || cancel.textContent.trim() !== cancelText) found.push(`add form: Cancel is not the row's last button at ${w} px (RA113.7)`)
    else if (buttons.length !== own + 1) found.push(`add form: the row holds ${buttons.length} buttons, wanted ${own + 1} at ${w} px (RA113.7)`)
    else if (own === 1 && buttons[0].textContent.trim() !== readAgain) found.push(`add form: the row's own button is not Read again at ${w} px (RA113.6)`)
    else if (cancel.getBoundingClientRect().height < 40) found.push(`add form: Cancel under 40 px tall at ${w} px (SA112.3)`)
    if (own === 1 && buttons.length === 2) {
      const gap = buttons[1].getBoundingClientRect().left - buttons[0].getBoundingClientRect().right
      const below = buttons[1].getBoundingClientRect().top - buttons[0].getBoundingClientRect().bottom
      if (below < 1 && Math.abs(gap - 8) > 1) found.push(`add form: ${gap.toFixed(1)} px between the row's buttons, wanted 8 at ${w} px (RA113.6)`)
    }
    const above = row.previousElementSibling
    if (above) {
      const gap = row.getBoundingClientRect().top - above.getBoundingClientRect().bottom
      if (Math.abs(gap - 12) > 1) found.push(`add form: ${gap.toFixed(1)} px above the row, wanted 12 at ${w} px (SA112.3)`)
    }
    if (document.documentElement.scrollWidth > window.innerWidth + 1) found.push(`add form: the page scrolls sideways at ${w} px (SA112.3)`)
    return found
  }, [width, S['names-failed'] ?? 'MISSING names-failed', S['confirm-cancel'], S['read-again']])
}

/** Brief 113 (RA113.1): the in-use file's names are a list right after its label (the stub's vision row:
 *  `qwen4-35b-vision` and `embed, test`), the list's left edge the reason's, its top 4 px under the label,
 *  muted, and no sideways scroll. */
async function inUseList(page, width) {
  return page.evaluate(([w, many]) => {
    const found = []
    const reason = [...document.querySelectorAll('fieldset.delete-files label.check span')].find((s) => s.textContent.trim() === many)
    if (!reason) return [`in-use list: no reason "${many}" at ${w} px (RA113.1)`]
    const label = reason.closest('label')
    const list = label.nextElementSibling
    if (!list || list.tagName !== 'UL') return [`in-use list: no ul right after the label at ${w} px (RA113.1)`]
    const items = [...list.querySelectorAll('li')].map((li) => li.textContent)
    if (items.length !== 2 || items[1] !== 'embed, test') found.push(`in-use list: items ${JSON.stringify(items)} at ${w} px (RA113.1)`)
    // The first item's left edge (the ul's own box includes its padding for the markers).
    if (Math.abs(list.querySelector('li').getBoundingClientRect().left - reason.getBoundingClientRect().left) > 1)
      found.push(`in-use list: the first item's left edge is not the reason's at ${w} px (RA113.1)`)
    if (getComputedStyle(list).listStyleType !== 'disc') found.push(`in-use list: list-style-type is ${getComputedStyle(list).listStyleType}, wanted disc at ${w} px (RA113.1)`)
    // --space-2 (8 px) to the next file row, when there is one.
    const nextRow = list.nextElementSibling
    if (nextRow) {
      const below = nextRow.getBoundingClientRect().top - list.getBoundingClientRect().bottom
      if (Math.abs(below - 8) > 1) found.push(`in-use list: ${below.toFixed(1)} px above the next file row, wanted 8 at ${w} px (RA113.1)`)
    }
    const gap = list.getBoundingClientRect().top - label.getBoundingClientRect().bottom
    if (Math.abs(gap - 4) > 1) found.push(`in-use list: ${gap.toFixed(1)} px under the label, wanted 4 at ${w} px (RA113.1)`)
    if (getComputedStyle(list).color !== getComputedStyle(reason).color) found.push(`in-use list: not the reason's muted colour at ${w} px (RA113.1)`)
    if (document.documentElement.scrollWidth > window.innerWidth + 1) found.push(`in-use list: the page scrolls sideways at ${w} px (RA113.1)`)
    return found
  }, [width, S['delete-file-in-use-many'] ?? 'MISSING delete-file-in-use-many'])
}

/** Brief 112 (SA112.16): the shared-file alert lists six profiles as six items. */
async function sharedAlertItems(page, width) {
  return page.evaluate((w) => {
    const n = document.querySelectorAll('.save-bar [role="alert"] li').length
    const found = n === 6 ? [] : [`shared alert: ${n} items, wanted 6 at ${w} px (SA112.16)`]
    if (document.documentElement.scrollWidth > window.innerWidth + 1) found.push(`shared alert: the page scrolls sideways at ${w} px (SA112.15)`)
    return found
  }, width)
}

/** Brief 106.9: the prepare card's measured look: a 1 px border and 16 px padding, 12 px gaps between
 *  its direct children (the Notice's too), the title said once, each found file's name above its muted
 *  line and left-aligned, no sideways scroll at 320 px, and a scan refusal above Cancel. */
async function prepareCardGeometry(page, width) {
  return page.evaluate((w) => {
    const found = []
    const card = document.querySelector('main .strata-prepare')
    if (!card) return [`prepare card: missing at ${w} px (106.9)`]
    const r = (n) => Math.round(n * 10) / 10
    const cs = getComputedStyle(card)
    if (cs.borderTopWidth !== '1px' || cs.borderTopStyle === 'none')
      found.push(`prepare card: border ${cs.borderTopWidth} ${cs.borderTopStyle}, wanted 1px at ${w} px (106.1)`)
    for (const side of ['Top', 'Right', 'Bottom', 'Left'])
      if (cs['padding' + side] !== '16px') found.push(`prepare card: padding-${side.toLowerCase()} ${cs['padding' + side]}, wanted 16px at ${w} px (106.1)`)
    if (cs.boxShadow !== 'none') found.push(`prepare card: has a shadow at ${w} px (106.1)`)
    const kids = [...card.children].filter((k) => {
      const b = k.getBoundingClientRect()
      return b.height > 0 && getComputedStyle(k).position !== 'absolute'
    })
    for (let i = 1; i < kids.length; i++) {
      const gap = kids[i].getBoundingClientRect().top - kids[i - 1].getBoundingClientRect().bottom
      if (Math.abs(gap - 12) > 1)
        found.push(`prepare card: gap ${r(gap)} px above child ${i} (${kids[i].tagName.toLowerCase()}), wanted 12 at ${w} px (106.1, 106.6)`)
    }
    const title = card.querySelector('[role="status"]')?.textContent?.match(/^Strata found (.*) to prepare\.$/)?.[1]
    if (title) {
      const same = [...card.querySelectorAll('*')].filter((e) => e.children.length === 0 && e.textContent.trim() === title)
      if (same.length > 0) found.push(`prepare card: ${same.length} element(s) repeat the build title "${title}" at ${w} px (106.2)`)
    }
    // Direct children only: the notice's own catalog list (brief 116) is not the Found list.
    const caption = [...card.children].filter((p) => p.tagName === 'P').find((p) => p.nextElementSibling?.tagName === 'UL' && p.nextElementSibling.getAttribute('aria-labelledby') === p.id && p.id)
    if (caption) {
      for (const li of caption.nextElementSibling.querySelectorAll('li')) {
        const [name, meta] = li.children
        if (!name || !meta) { found.push(`prepare card: a found file has no name and meta lines at ${w} px (106.4)`); continue }
        const a = name.getBoundingClientRect()
        const b = meta.getBoundingClientRect()
        if (!(a.bottom <= b.top + 1)) found.push(`prepare card: name bottom ${r(a.bottom)} px not above its line's top ${r(b.top)} px at ${w} px (106.4)`)
        if (Math.abs(a.left - b.left) > 1) found.push(`prepare card: name left ${r(a.left)} px, line left ${r(b.left)} px at ${w} px (106.4)`)
      }
    }
    const alert = card.querySelector(':scope > [role="alert"]')
    const cancel = card.querySelector('.save-actions button.secondary')
    if (alert && cancel && !(alert.getBoundingClientRect().top < cancel.getBoundingClientRect().top))
      found.push(`prepare card: the scan refusal is not above Cancel at ${w} px (106.7)`)
    // 107.1: one left edge: the first interactive or text box of each direct child starts at the card's content-box left.
    const contentLeft = card.getBoundingClientRect().left + card.clientLeft + parseFloat(cs.paddingLeft)
    for (const k of kids) {
      const box = k.matches('.field')
        ? (k.querySelector('input, label, select') ?? k)
        : (k.querySelector('input[type="radio"]') ?? k)
      const left = box.getBoundingClientRect().left
      if (Math.abs(left - contentLeft) > 1)
        found.push(`prepare card: a ${k.tagName.toLowerCase()} child starts at ${r(left)} px, the content box at ${r(contentLeft)} px at ${w} px (107.1)`)
    }
    // 107.2: in each switch field the hint is under the label, on its own line, at the label's left.
    for (const sw of card.querySelectorAll('input[role="switch"]')) {
      const label = sw.closest('label')
      const hint = document.getElementById(sw.getAttribute('aria-describedby') ?? '')
      if (!label || !hint) continue
      const a = label.getBoundingClientRect()
      const b = hint.getBoundingClientRect()
      if (b.top < a.bottom - 1) found.push(`prepare card: a switch hint top ${r(b.top)} px is above its label bottom ${r(a.bottom)} px at ${w} px (107.2)`)
      if (Math.abs(b.left - a.left) > 1) found.push(`prepare card: a switch hint left ${r(b.left)} px, label left ${r(a.left)} px at ${w} px (107.2)`)
    }
    if (w <= 320 && card.scrollWidth !== card.clientWidth)
      found.push(`prepare card: scrollWidth ${card.scrollWidth} != clientWidth ${card.clientWidth} at ${w} px (106.9)`)
    return found
  }, width)
}

/** Brief 107.19: the Strata note sits in the Engine fieldset's control column: its left equals the
 *  radios' left at 1280 px (1 px), its top is below the last radio's bottom, it is not a direct child of the
 *  form (`form > p.note` count 0), and no sideways scroll at 320 px. */
async function strataNoteGeometry(page, width) {
  return page.evaluate(([w, words]) => {
    const found = []
    const form = document.querySelector('main form')
    const fs = [...document.querySelectorAll('main form fieldset')].find((f) => f.querySelector(':scope > legend')?.textContent.trim() === 'Engine')
    const note = fs && [...fs.querySelectorAll('.field-hint')].find((p) => p.textContent.includes(words))
    if (!form || !note) return [`strata note: not inside the Engine fieldset as .field-hint at ${w} px (107.17)`]
    if ([...form.querySelectorAll(':scope > p.note')].some((p) => p.textContent.includes(words))) found.push(`strata note: a form > p.note holds the note at ${w} px (107.17)`)
    if (note.parentElement === form) found.push(`strata note: a direct child of the form at ${w} px (107.17)`)
    const radios = [...fs.querySelectorAll('input[type=radio]')]
    const last = radios[radios.length - 1].closest('label').getBoundingClientRect()
    const first = radios[0].closest('label').getBoundingClientRect()
    const n = note.getBoundingClientRect()
    const r = (x) => Math.round(x * 10) / 10
    if (n.top < last.bottom - 1) found.push(`strata note: top ${r(n.top)} px is above the last radio bottom ${r(last.bottom)} px at ${w} px (107.19)`)
    if (w >= 1280 && Math.abs(n.left - first.left) > 1) found.push(`strata note: left ${r(n.left)} px, radios left ${r(first.left)} px at ${w} px (107.17)`)
    if (w <= 320 && document.documentElement.scrollWidth !== document.documentElement.clientWidth)
      found.push(`strata note: sideways scroll at ${w} px (107.17)`)
    return found
  }, [width, NEW_ENGINE_NOTE])
}

// Brief 108 (the Default box): a finding for a `main select` with an option whose trimmed
// text is the word `default` (DB108a.3), and for a fieldset whose `default` box is checked
// and enabled while a select or a text input of the same fieldset is enabled (the box and
// the control then disagree).
async function defaultBox(page, width) {
  return page.evaluate(([w, word, boxWord]) => {
    const found = []
    for (const select of document.querySelectorAll('main select')) {
      if ([...select.options].some((o) => o.textContent.trim() === word))
        found.push(`default box: select ${select.id || select.name || '?'} lists a "${word}" option at ${w} px (DB108a.3)`)
    }
    for (const fs of document.querySelectorAll('main fieldset')) {
      // The word alone, or with what it stands for: "default (600 s)".
      const box = [...fs.querySelectorAll('input[type=checkbox]')].find((c) => {
        const said = c.closest('label')?.textContent.trim()
        return said === boxWord || said?.startsWith(`${boxWord} (`)
      })
      if (!box || !box.checked || box.disabled) continue
      const open = [...fs.querySelectorAll('select, input[type=text], input:not([type])')].find((c) => c !== box && !c.disabled)
      if (open) found.push(`default box: the box is checked and enabled while ${open.tagName.toLowerCase()} ${open.id || '?'} is enabled at ${w} px (DB108a.2)`)
    }
    return found
  }, [width, S['option-default'], S['field-default']])
}

// Brief 108e (DB108e.4b): a ticked words default is a `span.default-words` in the control's
// place; it wraps, so it must not be cut (scrollWidth over clientWidth by more than 1 px) nor
// end outside its row, and nothing on the page scrolls sideways. A disabled text input of a
// ticked fieldset must not hold words (the words are the span's now).
async function defaultWordsFit(page, width) {
  const words = Object.entries(S)
    .filter(([k]) => k.startsWith('field-default-words'))
    .map(([, v]) => v.split('{0}')[0])
    .filter((v) => v !== '')
  return page.evaluate(([w, boxWord, wordList]) => {
    const found = []
    for (const span of document.querySelectorAll('main span.default-words')) {
      if (span.scrollWidth > span.clientWidth + 1)
        found.push(`default words: ${span.id || '?'} is cut: scrollWidth ${span.scrollWidth} px over clientWidth ${span.clientWidth} px at ${w} px (DB108e.4b)`)
      const row = span.closest('fieldset')
      if (row) {
        const a = span.getBoundingClientRect()
        const b = row.getBoundingClientRect()
        if (a.right > b.right + 1 || a.left < b.left - 1)
          found.push(`default words: ${span.id || '?'} ends outside its row (${Math.round(a.left)}-${Math.round(a.right)} px, row ${Math.round(b.left)}-${Math.round(b.right)} px) at ${w} px (DB108e.4b)`)
      }
    }
    const root = document.documentElement
    if (root.scrollWidth > root.clientWidth + 1)
      found.push(`default words: the page scrolls sideways (documentElement.scrollWidth ${root.scrollWidth} px over ${root.clientWidth} px) at ${w} px (DB108e.4b)`)
    for (const el of document.querySelectorAll('main, main fieldset, main .field, main .field-control'))
      if (el.scrollWidth > el.clientWidth + 1)
        found.push(`default words: ${el.tagName.toLowerCase()}.${el.className} scrolls sideways (${el.scrollWidth} px over ${el.clientWidth} px) at ${w} px (DB108e.4b)`)
    for (const fs of document.querySelectorAll('main fieldset')) {
      // The word alone, or with what it stands for: "default (600 s)".
      const box = [...fs.querySelectorAll('input[type=checkbox]')].find((c) => {
        const said = c.closest('label')?.textContent.trim()
        return said === boxWord || said?.startsWith(`${boxWord} (`)
      })
      if (!box || !box.checked) continue
      for (const input of fs.querySelectorAll('input[type=text]'))
        if (input.disabled && wordList.some((x) => input.value.startsWith(x)))
          found.push(`default words: ${input.id || '?'} still holds "${input.value}" in a disabled input at ${w} px (DB108e.4b)`)
    }
    return found
  }, [width, S['field-default'], words])
}

/** Brief 115 (CT115.1 to CT115.3): the actions cell of the Configurations table. Below 480 px
 *  the copy button sits above the minus, 8 px apart, right edges within 1 px, the first column
 *  at least 166 px and no GPU id split across lines; from 480 px the two share a top. */
async function configurationsActionsStacked(page, width) {
  return page.evaluate((w) => {
    const found = []
    const table = document.querySelector('main table.instance-profile-models')
    if (table === null) return ['no Configurations table (CT115.1)']
    const rows = [...table.tBodies[0].rows]
    for (const row of rows) {
      const cell = row.cells[row.cells.length - 1]
      const copy = cell.querySelector('button.ot-another')
      const minus = cell.querySelector('button[id$="-minus"]')
      if (copy === null || minus === null) {
        found.push('a row has no copy or no minus button (CT115.1)')
        continue
      }
      const c = copy.getBoundingClientRect()
      const m = minus.getBoundingClientRect()
      if (w < 480) {
        if (Math.abs(m.top - c.bottom - 8) > 1) found.push(`the minus starts ${(m.top - c.bottom).toFixed(1)} px under the copy button at ${w} px, wanted 8 (CT115.1)`)
        if (Math.abs(c.right - m.right) > 1) found.push(`the buttons' right edges differ: ${c.right.toFixed(1)} against ${m.right.toFixed(1)} at ${w} px (CT115.1)`)
        if (Math.abs(c.width - 40) > 1 || Math.abs(c.height - 40) > 1 || Math.abs(m.width - 40) > 1 || Math.abs(m.height - 40) > 1) found.push(`a button is not 40 by 40 px at ${w} px (CT115.1)`)
      } else if (Math.abs(c.top - m.top) > 1) {
        found.push(`the two buttons do not share a top at ${w} px: ${c.top.toFixed(1)} against ${m.top.toFixed(1)} (CT115.1)`)
      }
    }
    if (w < 480) {
      const first = rows[0].cells[0].getBoundingClientRect().width
      if (first < 166) found.push(`the first column is ${first.toFixed(0)} px at ${w} px, wanted at least 166 (CT115.2)`)
      const oneLine = (host) => {
        const out = []
        const walker = document.createTreeWalker(host, NodeFilter.SHOW_TEXT)
        for (let n = walker.nextNode(); n !== null; n = walker.nextNode()) {
          for (const m of n.data.matchAll(/[A-Za-z]+\d+/g)) {
            const r = document.createRange()
            r.setStart(n, m.index)
            r.setEnd(n, m.index + m[0].length)
            if (r.getClientRects().length > 1) out.push(m[0])
          }
        }
        return out
      }
      for (const part of table.querySelectorAll('.placement-inline .placement-part')) {
        if (part.getClientRects().length === 0) continue
        for (const id of oneLine(part)) found.push(`the id ${id} is split across lines at ${w} px (CT115.2)`)
      }
      const second = rows.find((r) => r.cells[0].textContent.includes('Qwen3-27B'))
      const gpus = second === undefined ? null : [...second.cells[0].querySelectorAll('.placement-part')].find((p) => /CUDA0, ROCm0/.test(p.textContent))
      if (gpus === null || gpus === undefined) found.push('no Qwen3-27B two-id part (CT115.2)')
      else {
        // Only the ids' own text: the visually-hidden ", " and the decorative dot add boxes a pixel apart.
        const tops = []
        const walker = document.createTreeWalker(gpus, NodeFilter.SHOW_TEXT)
        for (let n = walker.nextNode(); n !== null; n = walker.nextNode()) {
          if (n.parentElement.closest('.visually-hidden, [aria-hidden="true"]') !== null) continue
          for (const m of n.data.matchAll(/[A-Za-z]+\d+/g)) {
            const r = document.createRange()
            r.setStart(n, m.index)
            r.setEnd(n, m.index + m[0].length)
            for (const q of r.getClientRects()) if (!tops.some((t) => Math.abs(t - q.top) < 4)) tops.push(q.top)
          }
        }
        if (tops.length !== 1) found.push(`the two-id part of Qwen3-27B takes ${tops.length} lines at ${w} px, wanted 1 (CT115.2)`)
      }
    }
    if (document.documentElement.scrollWidth > window.innerWidth) found.push(`sideways scroll at ${w} px (CT115.2)`)
    return found
  }, width)
}

/** Brief 115 (CT115.4, CT115.5): the Strata mark of an Overview tile. The Strata line starts
 *  with an aria-hidden icon, no llama.cpp line has one, the lines are as high as each other
 *  and the icon is centred on the text. */
async function strataTileMark(page, width) {
  return page.evaluate((w) => {
    const found = []
    const lines = [...document.querySelectorAll('li.tile .tile-engine')]
    const strata = lines.filter((l) => l.textContent.trim() === 'Strata instance')
    const llama = lines.filter((l) => l.textContent.trim() === 'llama.cpp instance')
    if (strata.length === 0) return ['no Strata tile line (CT115.4)']
    for (const l of llama) {
      if (l.querySelector('svg.icon') !== null) found.push('a llama.cpp tile line has an icon (CT115.4)')
    }
    for (const l of strata) {
      const icon = l.firstElementChild
      if (icon === null || !icon.matches('svg.icon[aria-hidden="true"]')) {
        found.push(`the Strata line's first element child is not an aria-hidden svg.icon at ${w} px (CT115.4)`)
        continue
      }
      const ib = icon.getBoundingClientRect()
      const range = document.createRange()
      const text = [...l.childNodes].find((n) => n.nodeType === Node.TEXT_NODE && n.data.trim() !== '')
      if (text === undefined) {
        found.push('the Strata line holds no words (CT115.4)')
        continue
      }
      range.selectNodeContents(text)
      const tb = range.getBoundingClientRect()
      if (Math.abs((ib.top + ib.bottom) / 2 - (tb.top + tb.bottom) / 2) > 1) found.push(`the icon's centre is off the text's centre by more than 1 px at ${w} px (CT115.5)`)
      if (llama.length > 0 && Math.abs(l.getBoundingClientRect().height - llama[0].getBoundingClientRect().height) > 1) found.push(`the Strata line is ${l.getBoundingClientRect().height.toFixed(1)} px high, a llama.cpp line ${llama[0].getBoundingClientRect().height.toFixed(1)} px (CT115.5)`)
    }
    if (document.documentElement.scrollWidth > window.innerWidth) found.push(`sideways scroll at ${w} px (CT115.5)`)
    return found
  }, width)
}

/** Brief 120 (FU120.1, FU120.2): every radio on the page is 24 px square (0.5 px), and every radio
 *  and every Devices checkbox has its centre within 1 px of the centre of its label's first line of
 *  words. The label is the input's own label (an ancestor or `label[for]`), the line its first
 *  visible text node's first client rect. */
async function choiceCentred(page, width) {
  return page.evaluate((w) => {
    const found = []
    const inputs = [...document.querySelectorAll('main input[type="radio"], main .devices-rows input[type="checkbox"]')].filter((i) => i.getBoundingClientRect().width > 0)
    if (inputs.length === 0) return [`no radio or Devices checkbox on the page at ${w} px (FU120.1)`]
    for (const input of inputs) {
      const b = input.getBoundingClientRect()
      const name = `${input.type} ${input.id || input.name || ''}`
      const root = parseFloat(getComputedStyle(document.documentElement).fontSize)
      const want = 1.5 * root
      const tol = Math.max(0.5, root / 16)
      if (input.type === 'radio' && (Math.abs(b.width - want) > tol || Math.abs(b.height - want) > tol)) found.push(`${name} is ${b.width.toFixed(1)} by ${b.height.toFixed(1)} px, not ${want} (1.5 x the root size) at ${w} px (FU120.2)`)
      const label = input.closest('label') ?? (input.id ? document.querySelector(`label[for="${CSS.escape(input.id)}"]`) : null)
      if (label === null) {
        found.push(`${name} has no label at ${w} px`)
        continue
      }
      const walker = document.createTreeWalker(label, NodeFilter.SHOW_TEXT)
      let text = null
      for (let n = walker.nextNode(); n !== null; n = walker.nextNode()) {
        if (n.data.trim() === '' || n.parentElement.closest('.visually-hidden, [aria-hidden="true"], svg') !== null) continue
        text = n
        break
      }
      if (text === null) {
        found.push(`${name}'s label holds no words at ${w} px`)
        continue
      }
      const range = document.createRange()
      range.selectNodeContents(text)
      const line = range.getClientRects()[0]
      if (line === undefined) continue
      const off = (b.top + b.bottom) / 2 - (line.top + line.bottom) / 2
      if (Math.abs(off) > Math.max(1, root / 16)) found.push(`${name}'s centre is ${off.toFixed(1)} px off its first line's centre at ${w} px (FU120.1, FU120.2)`)
    }
    return found
  }, width)
}

/** Brief 120 (FU120.3): the layer split's track keeps its x and width (1 px) when the Default box is
 *  clicked, and its y (1 px) from 960 px; at 320 px the y may move by the value's own line. Positions
 *  are read relative to the card's fieldset, as the click scrolls the page. The track sits below the
 *  value, and the value is bold (600 or more). The box is clicked and clicked back. */
async function splitTrackSteady(page, width) {
  const measure = () =>
    page.evaluate(() => {
      const block = document.querySelector('.range-block')
      if (block === null) return null
      const track = block.querySelector('.range-track')
      const value = block.querySelector('.range-value')
      if (track === null || value === null) return { missing: track === null ? 'range-track' : 'range-value' }
      const origin = block.closest('fieldset').getBoundingClientRect()
      const t = track.getBoundingClientRect()
      const v = value.getBoundingClientRect()
      return { x: t.left - origin.left, y: t.top - origin.top, w: t.width, valueBottom: v.bottom - origin.top, valueH: v.height, weight: Number(getComputedStyle(value).fontWeight) }
    })
  const before = await measure()
  if (before === null) return [`no .range-block at ${width} px (FU120.3)`]
  if (before.missing) return [`no .${before.missing} in the range block at ${width} px (FU120.3)`]
  const found = []
  if (before.y < before.valueBottom - 0.5) found.push(`the track's top ${before.y.toFixed(1)} is above the value's bottom ${before.valueBottom.toFixed(1)} at ${width} px (FU120.3)`)
  if (!(before.weight >= 600)) found.push(`the value's font-weight is ${before.weight}, under 600 at ${width} px (FU120.3)`)
  const box = page.locator(`main fieldset:has(> legend :text-is("${S['strata-entry-layer-split']}")) input[type="checkbox"]`).first()
  await box.click()
  const auto = S['strata-entry-split-auto']
  try {
    await page.waitForFunction((word) => document.querySelector('.range-block .range-value')?.textContent?.trim() === word, auto, { timeout: 3000 })
  } catch {
    await box.click()
    return [...found, `the value never read "${auto}" after ticking Default at ${width} px (FU120.3)`]
  }
  const after = await measure()
  await box.click()
  if (after === null || after.missing) return [...found, `the range block is gone after ticking Default at ${width} px (FU120.3)`]
  for (const [k, tol] of [['x', 1], ['w', 1]])
    if (Math.abs(before[k] - after[k]) > tol) found.push(`the track's ${k} moved ${before[k].toFixed(1)} to ${after[k].toFixed(1)} px on ticking Default at ${width} px (FU120.3)`)
  if (width >= 960) {
    if (Math.abs(before.y - after.y) > 1) found.push(`the track's y moved ${before.y.toFixed(1)} to ${after.y.toFixed(1)} px on ticking Default at ${width} px (FU120.3)`)
  } else if (Math.abs(after.y - after.valueBottom - (before.y - before.valueBottom)) > 1) {
    found.push(`the track's distance under the value changed ${(before.y - before.valueBottom).toFixed(1)} to ${(after.y - after.valueBottom).toFixed(1)} px on ticking Default at ${width} px (FU120.3)`)
  }
  return found
}

/** Brief 120 (FU120.4): with two builds the Backend select holds the choose prompt and the two builds. */
async function backendSelectOptions(page, width) {
  return page.evaluate(([w, label]) => {
    const group = [...document.querySelectorAll('main fieldset')].find((f) => (f.querySelector('legend')?.textContent ?? '').includes(label))
    const select = group?.querySelector('select')
    if (select === null || select === undefined) return [`no Backend select at ${w} px (FU120.4)`]
    return select.options.length === 3 ? [] : [`the Backend select has ${select.options.length} options, not 3 at ${w} px (FU120.4)`]
  }, [width, S['strata-server-backend']])
}

/** Brief 120 (FU120.6): the Show log link is on the state line. From 960 px its top is within 4 px of
 *  the state paragraph's top and its left is right of the state words; at 320 px it is on the state's
 *  row or directly under it, never under the run buttons. */
async function showLogOnStateLine(page, width) {
  return page.evaluate(([w, start]) => {
    const link = document.querySelector('a.instance-show-log')
    const state = document.querySelector('p.instance-state')
    if (link === null || state === null) return [`no Show log link or state line at ${w} px (FU120.6)`]
    const found = []
    const l = link.getBoundingClientRect()
    const s = state.getBoundingClientRect()
    const range = document.createRange()
    range.selectNodeContents(state)
    const words = range.getBoundingClientRect()
    const run = [...document.querySelectorAll('main button')].find((b) => b.textContent.trim() === start)
    if (w >= 960) {
      if (Math.abs(l.top - s.top) > 4) found.push(`the link's top ${l.top.toFixed(1)} is not within 4 px of the state's top ${s.top.toFixed(1)} at ${w} px (FU120.6)`)
      if (l.left < words.right - 0.5) found.push(`the link's left ${l.left.toFixed(1)} is not right of the state words' right ${words.right.toFixed(1)} at ${w} px (FU120.6)`)
    } else if (run !== undefined && l.top >= run.getBoundingClientRect().top - 0.5) {
      found.push(`the link is under the run buttons at ${w} px (FU120.6)`)
    }
    return found
  }, [width, S['run-start']])
}

/** Brief 120 (FU120.7): Save address is under its controls. From 720 px its left edge is the Port
 *  checkbox's left (1 px); at 320 px it is the section's content left (1 px). */
async function saveAddressColumn(page, width) {
  return page.evaluate(([w, save, port]) => {
    const button = [...document.querySelectorAll('main section button')].find((b) => b.textContent.trim() === save)
    if (button === undefined) return [`no Save address button at ${w} px (FU120.7)`]
    const section = button.closest('section')
    const b = button.getBoundingClientRect()
    if (w >= 720) {
      const group = [...section.querySelectorAll('fieldset')].find((f) => (f.querySelector('legend')?.textContent ?? '').includes(port))
      const box = group?.querySelector('input[type="checkbox"]')
      if (box === null || box === undefined) return [`no Port checkbox at ${w} px (FU120.7)`]
      const x = box.getBoundingClientRect().left
      return Math.abs(b.left - x) > 1 ? [`Save address' left ${b.left.toFixed(1)} is not the Port checkbox's left ${x.toFixed(1)} at ${w} px (FU120.7)`] : []
    }
    if (w <= 480) {
      const cs = getComputedStyle(section)
      const x = section.getBoundingClientRect().left + parseFloat(cs.paddingLeft) + parseFloat(cs.borderLeftWidth)
      return Math.abs(b.left - x) > 1 ? [`Save address' left ${b.left.toFixed(1)} is not the section's content left ${x.toFixed(1)} at ${w} px (FU120.7)`] : []
    }
    return []
  }, [width, S['instance-address-save'], S['instance-address-port']])
}

/** Brief 117 (FV117.4, FV117.6): after a press on the opener, the form is in view with 24 px
 *  under it, or its top meets the window's top when it is taller; the focus is where the
 *  pattern puts it. The state names the form (`view.form`) and the focus (`view.focus`: a
 *  selector, or 'first' for the form's first field). Brief 115's add form is one of them. */
async function formInView(page, width, state) {
  const view = state.view
  return page.evaluate(([w, view]) => {
    const found = []
    const form = document.querySelector(view.form)
    if (form === null) return [`no form ${view.form} (FV117.4)`]
    const r = form.getBoundingClientRect()
    const H = window.innerHeight
    const atEnd = window.scrollY + H >= document.documentElement.scrollHeight - 1
    if (r.height + 24 <= H) {
      const limit = atEnd ? H + 1 : H - 24 + 1
      if (r.top < -1 || r.bottom > limit) found.push(`the form is not in view at ${w} px: top ${r.top.toFixed(1)}, bottom ${r.bottom.toFixed(1)}, window ${H}, bottom limit ${limit}, page end ${atEnd} (FV117.4)`)
    } else if (Math.abs(r.top) > 1) found.push(`the form is taller than the window and its top is ${r.top.toFixed(1)} px, wanted 0 (FV117.4)`)
    const active = document.activeElement
    if (view.focus === 'first') {
      const first = form.querySelector('input:not([type="hidden"]), select, textarea')
      if (active === null || active !== first) found.push('the focus is not on the form\'s first field (FV117.4)')
    } else if (active === null || !active.matches(view.focus)) found.push(`the focus is not on ${view.focus} (FV117.4)`)
    if (document.documentElement.scrollWidth > window.innerWidth) found.push(`sideways scroll at ${w} px (FV117.4)`)
    return found
  }, [width, view])
}

/** Brief 118 (RC118.1, RC118.2): the offer's ended paragraph names each restarted instance as a
 *  link to its page, inside the paragraph's box, with no sideways scroll. The state names the
 *  hrefs in order (`sentLinks`). */
async function restartSentLinks(page, width, state) {
  return page.evaluate(([w, want]) => {
    const found = []
    const p = document.querySelector('main .restart-offer p.restart-offer-status:not([role])')
    if (p === null) return ['no ended paragraph (RC118.1)']
    const links = [...p.querySelectorAll('a')]
    const hrefs = links.map((a) => a.getAttribute('href'))
    if (JSON.stringify(hrefs) !== JSON.stringify(want)) found.push(`the paragraph's links are ${JSON.stringify(hrefs)}, wanted ${JSON.stringify(want)} (RC118.1)`)
    const box = p.getBoundingClientRect()
    for (const a of links) {
      if (a.textContent.trim() === '') found.push('a link has no text (RC118.1)')
      for (const r of a.getClientRects()) if (r.right > box.right + 1 || r.left < box.left - 1) found.push(`a link sticks out of the paragraph at ${w} px (RC118.2)`)
    }
    if (document.documentElement.scrollWidth > window.innerWidth) found.push(`sideways scroll at ${w} px (RC118.2)`)
    return found
  }, [width, state.sentLinks])
}

/** Brief 119 (NR119.1, NR119.5): the New instance form's Read again sits in the Instance profile
 *  field after the failure words, 40 px high, at the words' left edge, and nothing scrolls
 *  sideways. */
async function readAgainInField(page, width) {
  return page.evaluate(([w, words, again]) => {
    const found = []
    const form = document.querySelector('main form')
    if (form === null) return ['no form (NR119.1)']
    const para = [...form.querySelectorAll('p[role="status"]')].find((p) => p.textContent.trim() === words)
    const button = [...form.querySelectorAll('button')].find((b) => b.textContent.trim() === again)
    if (!para) return [`the failure words "${words}" are not in a status paragraph (NR119.4)`]
    if (!button) return ['no Read again in the form (NR119.1)']
    if (para.parentElement !== button.parentElement) found.push('the Read again is not in the words\' field (NR119.1)')
    const p = para.getBoundingClientRect()
    const b = button.getBoundingClientRect()
    if (b.top < p.bottom - 1) found.push(`the Read again is not under the words at ${w} px (NR119.5)`)
    if (Math.abs(b.height - 40) > 1) found.push(`the Read again is ${b.height.toFixed(1)} px high, wanted 40 (NR119.5)`)
    if (Math.abs(b.left - p.left) > 1) found.push(`the Read again's left is ${b.left.toFixed(1)}, the words' ${p.left.toFixed(1)} (NR119.5)`)
    if (!button.classList.contains('secondary')) found.push('the Read again is not .secondary (NR119.5)')
    if (document.documentElement.scrollWidth > window.innerWidth) found.push(`sideways scroll at ${w} px (NR119.5)`)
    return found
  }, [width, S['api-client-unavailable'], S['read-again']])
}

/** SL123.9: below 45em, --space-3 from the origin list to the "On this page" button. */
async function originButtonRoom(page, width) {
  return page.evaluate((w) => {
    if (window.matchMedia('(min-width: 45em)').matches) return []
    const list = document.querySelector('dl.assets')
    const button = document.getElementById('model-profile-jump-toggle')
    if (!list || !button) return [`origin room: no origin list or On this page button at ${w} px (SL123.9)`]
    const space = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--space-3'))
    const gap = button.getBoundingClientRect().top - list.getBoundingClientRect().bottom
    return Math.abs(gap - space) > 1 ? [`origin room: ${gap.toFixed(1)} px from the origin list to the button, wanted --space-3 at ${w} px (SL123.9)`] : []
  }, width)
}

/** The offer of the On request section (brief 127): its words start right of
 *  its box, on the box's line, and do not drop under it. */
async function offerBesideBox(page) {
  const at = await page.evaluate((start) => {
    const label = [...document.querySelectorAll('section#on-request label.check')]
      .find((one) => one.textContent.startsWith(start))
    if (label === undefined) return null
    const box = label.querySelector('input').getBoundingClientRect()
    const range = document.createRange()
    range.selectNodeContents(label)
    range.setStartAfter(label.querySelector('input'))
    const text = range.getClientRects()[0]
    return { boxRight: box.right, boxBottom: box.bottom, textLeft: text.left, textTop: text.top }
  }, S['on-request-turns-also'].split('{0}')[0])
  if (at === null) return ['offer-beside-box: no offer']
  return at.textLeft >= at.boxRight && at.textTop < at.boxBottom
    ? []
    : ['offer-beside-box: the text does not start right of its box']
}

/** Brief 131 UL131.4: below 45em the plot takes the chart's width, the top
 *  label above it and the 0 under it; from there both labels stand left of it. */
async function metricAxes(page, width) {
  const bad = await page.evaluate((narrow) => {
    const out = []
    for (const plot of document.querySelectorAll('.metric-chart .node-history-plot')) {
      const box = (s) => plot.querySelector(s).getBoundingClientRect()
      const whole = plot.getBoundingClientRect()
      const svg = box(':scope > svg')
      const top = box('.node-history-axis-top')
      const zero = box('.node-history-axis-zero')
      if (narrow) {
        if (Math.abs(svg.left - whole.left) > 1) out.push('the plot does not start at the chart')
        if (top.bottom > svg.top + 1) out.push('the top label does not end above the plot')
        if (zero.top < svg.bottom - 1) out.push('the 0 does not start under the plot')
      } else if (top.right > svg.left + 1 || zero.right > svg.left + 1) {
        out.push('an axis label is not left of the plot')
      }
    }
    return out
  }, width < 720)
  return bad.map((why) => `metric-axes: ${why}`)
}

/** Brief 131 UL131.5: the two times stay inside their chart. */
async function metricTimesInside(page) {
  const bad = await page.evaluate(() =>
    [...document.querySelectorAll('.metric-chart')].filter((chart) => {
      const whole = chart.getBoundingClientRect()
      return [...chart.querySelectorAll('.node-history-times time')].some((time) => {
        const r = time.getBoundingClientRect()
        return r.left < whole.left - 1 || r.right > whole.right + 1
      })
    }).length,
  )
  return bad ? ['metric-times-inside: a time leaves its chart'] : []
}

/** Brief 136 section 6: the three plots share their left and right edges. */
async function speedsPlots(page) {
  const sides = await page.evaluate(() =>
    [...document.querySelectorAll('main section svg[preserveAspectRatio="none"]')].map((svg) => {
      const r = svg.getBoundingClientRect()
      return [r.left, r.right]
    }),
  )
  if (sides.length !== 3) return [`speeds-plots: ${sides.length} plots, not 3 (136 LT136.19)`]
  // LT136.19: the sentence beside its h2 from 45em, under it below; square caps.
  const style = await page.evaluate(() => {
    const wide = window.innerWidth >= 45 * 16
    const out = []
    for (const section of document.querySelectorAll('main section')) {
      const h2 = section.querySelector('h2').getBoundingClientRect()
      const p = section.querySelector('p')?.getBoundingClientRect()
      if (p === undefined) out.push('a chart with no sentence')
      else if (wide && (p.top >= h2.bottom || p.left < h2.right - 1)) out.push('a sentence not beside its h2')
      else if (!wide && p.top < h2.bottom - 1) out.push('a sentence not under its h2')
      const line = section.querySelector('svg path.node-history-avg')
      if (line && getComputedStyle(line).strokeLinecap !== 'square') out.push('a line without square caps')
    }
    return out
  })
  if (style.length) return style.map((why) => `speeds-plots: ${why} (136 LT136.19)`)
  // Brief 137 BA137.14: the axis top's unit is whole on its line; below 45em
  // the number is on that line too.
  const units = await page.evaluate(() => {
    const lines = (node) => {
      const range = document.createRange()
      range.selectNodeContents(node)
      const rects = [...range.getClientRects()].filter((r) => r.width > 0)
      return rects.filter((r, i) => !rects.slice(0, i).some((q) => r.top < q.bottom - 1 && q.top < r.bottom - 1)).length
    }
    const wide = window.innerWidth >= 45 * 16
    return [...document.querySelectorAll('main .node-history-axis-top')].flatMap((top) => {
      const unit = top.querySelector('span')
      if (unit === null) return ['an axis top with no span for its unit']
      if (lines(unit) !== 1) return [`the unit of "${top.textContent}" breaks`]
      if (!wide && lines(top) !== 1) return [`"${top.textContent}" is not on one line below 45em`]
      return []
    })
  })
  if (units.length) return units.map((why) => `speeds-plots: ${why} (137 BA137.14)`)
  return [0, 1]
    .filter((side) => Math.max(...sides.map((s) => s[side])) - Math.min(...sides.map((s) => s[side])) > 1)
    .map((side) => `speeds-plots: the plots' ${side ? 'right' : 'left'} edges differ (136 LT136.19)`)
}

/** Brief 136 LT136.23: the changes' numbers, on every plot and none over
 * another. */
async function speedsLabels(page) {
  const why = await page.evaluate(() => {
    const out = []
    for (const section of document.querySelectorAll('main section')) {
      const boxes = [...section.querySelectorAll('[aria-hidden="true"] *')]
        .filter((e) => e.childElementCount === 0 && /^[1-9]\d*(\u2013\d+)?$/.test(e.textContent.trim()))
        .map((e) => e.getBoundingClientRect())
      if (boxes.length === 0) out.push('a plot with no number over its changes')
      boxes.forEach((a, i) => {
        for (const b of boxes.slice(i + 1))
          if (a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom)
            out.push('two numbers overlap')
      })
    }
    const first = document.querySelector('main li > [aria-hidden="true"]')
    if (first === null || getComputedStyle(first).fontWeight !== '700') out.push("a row's number is not in weight 700")
    return out
  })
  return why.map((w) => `speeds-labels: ${w} (136 LT136.23)`)
}

/** Brief 136 LT136.19: at 960 x 860, one instance and no marks, the third
 * plot is whole in sight at arrival. */
async function speeds960Plots(page, width) {
  if (width !== 1280) return []
  const size = page.viewportSize()
  await page.setViewportSize({ width: 960, height: 860 })
  await page.waitForTimeout(200)
  const bottom = await page.evaluate(() => {
    const plots = document.querySelectorAll('main section svg[preserveAspectRatio="none"]')
    return plots.length === 3 ? plots[2].getBoundingClientRect().bottom : null
  })
  await page.setViewportSize(size)
  if (bottom === null) return ['speeds-960-plots: not three plots (136 LT136.19)']
  return bottom <= 860 ? [] : [`speeds-960-plots: the third plot ends at ${Math.round(bottom)} px of 860 (136 LT136.19)`]
}

/** Brief 137 BA137.10 to .12: the table of changes, at its own width, at 960
 * px, and at 320 px with the text at 100 and at 200 %. */
async function speedsChanges(page, width) {
  const read = () => page.evaluate((none) => {
    const box = document.querySelector('main h2 ~ div.table-scroll')
    if (box === null) return null
    const rects = (node) => {
      const range = document.createRange()
      range.selectNodeContents(node)
      return [...range.getClientRects()].filter((r) => r.width > 0)
    }
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize)
    const cells = [...box.querySelectorAll('tbody td')]
    const figures = cells.filter((c) => c.colSpan === 1)
    const edges = [1, 2, 3].map((column) => {
      const at = [
        box.querySelector('thead tr').cells[column],
        ...figures.filter((c) => c.cellIndex === column && (/^\d/.test(c.textContent) || c.textContent.trim() === none)),
      ].map((c) => Math.max(...rects(c).map((r) => r.right)))
      return Math.max(...at) - Math.min(...at)
    })
    const sides = [...box.querySelectorAll('tbody tr')].filter((tr) => tr.querySelector('th[scope="row"]'))
    const two = sides.filter((tr) => {
      const all = [...tr.cells].flatMap(rects)
      return Math.max(...all.map((r) => r.top)) >= Math.min(...all.map((r) => r.bottom))
    }).length
    const beside = sides.filter((tr) => {
      const count = tr.querySelector('th .muted')
      if (count === null) return false
      const name = [...tr.querySelector('th').childNodes].find((n) => n !== count && n.textContent.trim())
      const range = document.createRange()
      range.selectNode(name)
      return count.getBoundingClientRect().top < range.getClientRects()[0].bottom - 1
    }).length
    const frame = box.getBoundingClientRect()
    const firsts = [...box.querySelectorAll('tbody > tr:first-child > th')]
    return {
      edges,
      two,
      beside,
      wide: Math.max(frame.width, box.parentElement.querySelector('p')?.getBoundingClientRect().width ?? 0) - 48 * rem,
      over: box.scrollWidth - box.clientWidth,
      page: document.documentElement.scrollWidth - window.innerWidth,
      cut: firsts.filter((th) => rects(th).some((r) => r.left < frame.left - 1 || r.right > frame.right + 1)).length,
      broken: figures.filter((c) => /^[\d.,\s]+$/.test(c.textContent) && rects(c).length !== 1).length,
      heavy: firsts.every((th) => [...th.querySelectorAll('*')].some((e) => getComputedStyle(e).fontWeight === '600')),
      figured: figures.filter((c) => /^\d/.test(c.textContent)).every((c) => getComputedStyle(c).fontVariantNumeric.includes('tabular-nums')),
      top: cells.every((c) => getComputedStyle(c).verticalAlign === 'top'),
      // The head's rule, under each of its four cells, the empty one too.
      colours: new Set([...box.querySelector('thead tr').cells].map((c) => getComputedStyle(c).borderBottomColor)).size,
      ruled: [...box.querySelector('thead tr').cells].every((c) => parseFloat(getComputedStyle(c).borderBottomWidth) > 0 && getComputedStyle(c).borderBottomStyle !== 'none'),
    }
  }, S['speeds-side-none'])
  const found = []
  const fail = (why, criterion) => found.push(`speeds-changes: ${why} (137 ${criterion})`)
  const first = await read()
  if (first === null) return ['speeds-changes: no table of changes (137 BA137.2)']
  if (!first.ruled || first.colours !== 1) fail("the head's rule does not span all four columns in one colour", 'BA137.10')
  if (!first.heavy) fail('what changed is not at weight 600', 'BA137.3')
  if (!first.figured) fail('figures without tabular-nums', 'BA137.10')
  if (!first.top) fail('cells not aligned at the top', 'BA137.10')
  if (width === 1280) {
    const size = page.viewportSize()
    for (const at of [1280, 960]) {
      await page.setViewportSize({ width: at, height: size.height })
      await page.waitForTimeout(200)
      const got = await read()
      if (got.wide > 1) fail(`the paragraph or the box is ${Math.round(got.wide)} px over 48rem at ${at} px`, 'BA137.10')
      if (got.edges.some((d) => d > 1)) fail(`right edges differ by ${got.edges.map(Math.round).join(', ')} px at ${at} px`, 'BA137.10')
      if (got.two) fail(`${got.two} sides on two lines at ${at} px`, 'BA137.10')
    }
    await page.setViewportSize(size)
    return found
  }
  if (first.over > 0) fail(`the box scrolls sideways by ${first.over} px at ${width} px`, 'BA137.11')
  if (first.beside) fail(`${first.beside} counts beside the side's name at ${width} px`, 'BA137.11')
  // Set through the object model, which the content policy allows.
  await page.evaluate(() => { document.documentElement.style.fontSize = '200%' })
  await page.waitForTimeout(200)
  for (const end of [false, true]) {
    if (end) await page.evaluate(() => { document.querySelector('main h2 ~ div.table-scroll').scrollLeft = 1e6 })
    const got = await read()
    const where = end ? 'scrolled to its end' : 'at its start'
    if (got.cut) fail(`${got.cut} first rows cut at 200 % text, the box ${where}`, 'BA137.12')
    if (got.page > 0) fail(`the page scrolls sideways by ${got.page} px at 200 % text`, 'BA137.12')
    if (got.broken) fail(`${got.broken} figures broken at 200 % text`, 'BA137.12')
  }
  await page.evaluate(() => {
    document.querySelector('main h2 ~ div.table-scroll').scrollLeft = 0
    document.documentElement.style.fontSize = ''
  })
  return found
}

/** Brief 131 UL131.6: the strip icon's centre is within the first line of its text. */
async function stripIcon(page) {
  const why = await page.evaluate(() => {
    const span = document.querySelector('.logs-strip > span[role="status"]')
    const icon = span?.querySelector(':scope > svg.icon')
    if (!icon) return 'no icon inside the strip text'
    const text = [...span.childNodes].find((n) => n.nodeType === Node.TEXT_NODE && n.textContent.trim())
    if (!text) return 'the strip has no text'
    const range = document.createRange()
    range.selectNodeContents(text)
    const line = range.getClientRects()[0]
    const r = icon.getBoundingClientRect()
    const centre = r.top + r.height / 2
    return centre < line.top || centre > line.bottom ? 'the icon is off the first line of the text' : null
  })
  return why ? [`strip-icon: ${why}`] : []
}

const PROBES = {
  'metric-axes': metricAxes,
  'metric-times-inside': metricTimesInside,
  'strip-icon': stripIcon,
  'origin-button-room': originButtonRoom,
  'default-box': defaultBox,
  'configurations-actions-stacked': configurationsActionsStacked,
  'strata-tile-mark': strataTileMark,
  'choice-centred': choiceCentred,
  'offer-beside-box': offerBesideBox,
  'split-track-steady': splitTrackSteady,
  'backend-select-options': backendSelectOptions,
  'show-log-on-state-line': showLogOnStateLine,
  'save-address-column': saveAddressColumn,
  'form-in-view': formInView,
  'read-again-in-field': readAgainInField,
  'restart-sent-links': restartSentLinks,
  'default-words-fit': defaultWordsFit,
  'strata-note-geometry': strataNoteGeometry,
  'prepare-card-geometry': prepareCardGeometry,
  'add-form-cancel': addFormCancel,
  'arch-unknown-notice': archUnknownNotice,
  'entry-arch-unknown-line': entryArchUnknownLine,
  'focused-field-above-save-bar': focusedFieldAboveSaveBar,
  'outside-catalog-items-3': outsideCatalogItems3,
  'outside-catalog-none': outsideCatalogNone,
  'in-use-list': inUseList,
  'shared-alert-items': sharedAlertItems,
  'instance-profile-entry-name-field': instanceProfileEntryNameField,
  'instance-profile-entry-rename-ask': instanceProfileEntryRenameAsk,
  'instance-profile-switch': instanceProfileSwitch,
  'instance-profile-server-open': instanceProfileServerOpen,
  'instance-profile-server-chosen': instanceProfileServerChosen,
  'instance-profile-server-none': instanceProfileServerNone,
  'instance-profile-server-one': instanceProfileServerOne,
  'instance-profile-server-switch-done': instanceProfileServerSwitchDone,
  'instance-profile-switch-done': instanceProfileSwitchDone,
  'instance-profile-switch-one': instanceProfileSwitchOne,
  'placement-default': placementDefault,
  'placement-long': placementLong,
  'tile-failure-clamp': tileFailureClamp,
  'tile-failure-whole': tileFailureWhole,
  'instance-failure-gap': instanceFailureGap,
  'gpu-label-centres': gpuLabelCentres,
  'gpu-memory-indent': gpuMemoryIndent,
  'field-control-room': fieldControlRoom,
  'gateway-key-panel': gatewayKeyPanel,
  'gateway-keys-table': gatewayKeysTable,
  'gateway-section-end': gatewaySectionEnd,
  'gateway-switching': gatewaySwitching,
  'gateway-url-port': gatewayUrlPort,
  'gateway-tree': gatewayTree,
  'gateway-rows-960': gatewayRows960,
  'gateway-fold-ring': gatewayFoldRing,
  'gateway-settings-link': gatewaySettingsLink,
  'gateway-fold-states': gatewayFoldStates,
  'strip-icon-row': stripIconRow,
  speeds: speedsRows,
  'speeds-arrival': speedsArrival,
  'speeds-plots': speedsPlots,
  'speeds-labels': speedsLabels,
  'speeds-changes': speedsChanges,
  'speeds-960-plots': speeds960Plots,
  'draft-rows': draftRows,
  'ngram': ngramCard,
  'draft-quants': draftQuants,
  'search-rows': searchRows,
  'ple-field': pleField,
  'search-opener': searchOpener,
  'picker-spacing': pickerSpacing,
  'picker-geometry': pickerGeometry,
  'create-sending': createSending,
  'download-paint': downloadPaint,
  'held-geometry': heldGeometry,
  'notice-spacing': noticeSpacing,
  'grant-command': grantCommand,
  'path-whole': pathWhole,
  'nav-instance-line': navInstanceLine,
  'model-profiles-narrow': modelsListNarrow,
  'model-profiles-engines': modelsListEngines,
  'model-profile-parts': modelProfileParts,
  'model-profile-engines-row': modelProfileEnginesRow,
  'model-profile-remove-buttons': modelProfileRemoveButtons,
  'nav-column': navColumn,
  'instance-profiles-narrow': instanceListNarrow,
  'instance-profile-models-narrow': instanceProfileModelsNarrow,
  'model-profile-used-by-narrow': modelProfileUsedByNarrow,
  'placement-stacked': placementStacked,
  'instance-profile-models-fold': instanceProfileModelsFold,
  'server-profiles-narrow': serverListNarrow,
  'browse-scroll': browseScroll,
  'clash-geometry': clashGeometry,
  'web-confirm-geometry': webConfirmGeometry,
  'local-notice-geometry': localNoticeGeometry,
  'moved-panel-geometry': movedPanelGeometry,
  'start-from-stack': startFromStack,
  'gateway-switch-row': gatewaySwitchRow,
  'gateway-client-url-row': gatewayClientUrlRow,
  'stale-muted': staleMuted,
  'instance-notice': instanceNotice,
  'elsewhere-wrap': elsewhereWrap,
  'browse-under': browseUnder,
  'common-order': commonOrder,
  'gpu-link-focus': gpuLinkFocus,
  'copy-panel-box': copyPanelBox,
  'hint-tip-clear': hintTipClear,
  'run-verbs-centre': runVerbsCentre,
}

/** PL1's design review: at 320 px and 200 % text a window link's icons stay
 *  beside its words, between the top of the first word line and the bottom of
 *  the last, none alone on a line of its own. */
async function windowLinkIcons(page) {
  return page.evaluate(() => {
    const found = []
    for (const a of document.querySelectorAll('main a[target^="private-ai-"]')) {
      if (a.offsetParent === null) continue
      const words = []
      const walk = document.createTreeWalker(a, NodeFilter.SHOW_TEXT)
      for (let n = walk.nextNode(); n !== null; n = walk.nextNode()) {
        if (n.textContent.trim() === '' || n.parentElement.closest('.visually-hidden')) continue
        const range = document.createRange()
        range.selectNodeContents(n)
        words.push(...range.getClientRects())
      }
      for (const icon of a.querySelectorAll('svg')) {
        const r = icon.getBoundingClientRect()
        const middle = r.top + r.height / 2
        if (!(middle > Math.min(...words.map((w) => w.top)) && middle < Math.max(...words.map((w) => w.bottom))))
          found.push(`window-link-icons: an icon of "${a.textContent.trim().slice(0, 40)}" stands on a line with no word (PL1 review)`)
      }
    }
    return found
  })
}

const TEXT_PROBES = {
  'window-link-icons': windowLinkIcons,
  'origin-button-room': (page) => originButtonRoom(page, TEXT_WIDTH),
  // Brief 120 FU120.1, .2: the boxes stay centred on their first lines at 200 % text.
  'choice-centred': (page) => choiceCentred(page, TEXT_WIDTH),
  'offer-beside-box': offerBesideBox,
  'dialog-text': dialogText,
  'local-notice-text': localNoticeText,
  // Brief 108e (DB108e.4b): the default words wrap at 200 % text and with the 1.4.12 spacing.
  'default-words-fit': (page) => defaultWordsFit(page, TEXT_WIDTH),
}

/** What the state's `probe` measures, on the page at rest, at this width. A
 *  state carries one probe or a list of them, each run in turn. Each probe
 *  gates itself: the narrow-layout ones say nothing at or above the 480 px fold,
 *  where the layout does not fold, and `nav-column` says nothing below 960 px,
 *  where the nav is not a column. */
async function probed(page, state, width) {
  if (state.probe === undefined) return []
  const names = Array.isArray(state.probe) ? state.probe : [state.probe]
  const found = []
  for (const name of names) found.push(...(await PROBES[name](page, width, state)))
  return found
}

/** The state on the page: the stub's set, then the route. The stub keeps every
 *  key a /__set did not carry, so the state's own set goes after a reset to
 *  the default list of instances, the default tags, the fast reads and the
 *  answering node: the two tile states ask for list=many themselves, the tags
 *  state for tags=long, the loading ones for load=session or load=slow and the
 *  node states for node=down or node=long, the blocks state for split=layer,
 *  the placement state for ot=1, the delete state for used=1, the in-use state
 *  for instuse=race, the two restart offer states for restart2=1, the log states
 *  for their logs= value, the history states for their history= value, and a
 *  state that ran before them leaves none of them behind for the pages after
 *  it. A hash change does not reload the app, so every state starts from a blank
 *  page. */
const CARDS_FORGOTTEN = new WeakSet()

async function load(page, state, base) {
  const found = []
  // A state's `narrowHeight` is the viewport height at 320 px (the phone-size
  // page of brief 50's refusal, 50.7); every other state keeps HEIGHT.
  const size = page.viewportSize()
  const wanted = size && size.width === 320 && state.narrowHeight ? state.narrowHeight : HEIGHT
  if (size && size.height !== wanted) await page.setViewportSize({ width: size.width, height: wanted })
  for (const q of [
    'session=admin&list=one&tags=few&load=fast&node=ok&hf=none&hffiles=ok&hfsearch=ok&files=few&split=tensor&ot=none&used=0&usedby=short&instuse=free&listread=ok&addr=loopback&probe=default&devices=saved&devicesfail=ok&edevice=keep&failure=none&settings=ok&settingsput=none&ifaces=ok&gatewayput=none&names=ok&pname=short&unfitname=short&conflict=0&moved=0&main=file&projector=rows&draft=file&ple=0&mtp=0&draftput=none&draftlist=none&spec=default&specput=0&allreduce=default&ifname=none&downloads=none&linked=none&origin=none&dlpost=accept&dlread=none&restart2=0&gwkeys=two&gwroutes=two&traffic=idle&speeds=quiet&gwlive=none&stale=off&gwopen=no&gwrow=default&ram=ok&metrics=live&gqput=none&logs=lines&logstream=lines&history=ok&sensors=ok&shadows=none&ename=ok&rfail=0&strataactive=0&copygone=0&inst=active&iprofile=default&key=withheld&pool=short&placement=default&removable=0&unfit=0&disabled=none&enable=ok&engines=one&instengine=llama.cpp&strpack=set&stratacfg=none&stratasplit=none&stratashape=none&scan=ready&arch=known&modelpool=rows&discard=ok&copy=none&sharedfile=none&stratamodels=none&strbuilds=one&twoforms=off&dput=off&turns=none&siblings=0&pickread=ok&same=ok&vhost=short',
    state.set,
  ]) {
    const res = await fetch(`${base}/__set?${q}`)
    if (!res.ok) {
      found.push(`set request: ${res.status} ${res.statusText}`)
    }
  }
  // 23 K.5: a card's open state is remembered in `pai-cards:*` keys of the
  // origin's storage, and the text pass runs every state in one browser
  // context, so a Collapse all of one state would leak into the next: the keys
  // are forgotten before each page's scripts run.
  if (!CARDS_FORGOTTEN.has(page)) {
    CARDS_FORGOTTEN.add(page)
    await page.addInitScript(() => {
      try {
        for (const key of Object.keys(localStorage))
          if (key.startsWith('pai-cards:')) localStorage.removeItem(key)
      } catch {
        // No storage, nothing to forget.
      }
    })
  }
  // Brief 132: a state's `reducedMotion` asks for it as the system does; set
  // both ways, the page being shared between states.
  await page.emulateMedia({ reducedMotion: state.reducedMotion === true ? 'reduce' : 'no-preference' })
  await page.goto('about:blank')
  // A `hold` state: the stub keeps its reads open for seconds, so the network
  // never goes idle and 'networkidle' would only end at the navigation timeout.
  // The page is at rest once it is parsed: its skeleton is the state to read.
  const url = `${pageBase(base, state)}${state.hash}`
  if (state.hold !== true && state.hash === '#/traffic') await gotoBesideStream(page, url)
  else await page.goto(url, { waitUntil: state.hold === true ? 'domcontentloaded' : 'networkidle' })
  return found
}

/** 'networkidle' for the traffic window, whose live stream (brief 132) stays
 *  open: 500 ms with no other request under way. */
async function gotoBesideStream(page, url) {
  const open = new Set()
  const started = (r) => {
    if (!r.url().endsWith('/api/gateway/traffic')) open.add(r)
  }
  const ended = (r) => open.delete(r)
  page.on('request', started)
  page.on('requestfinished', ended)
  page.on('requestfailed', ended)
  try {
    await page.goto(url, { waitUntil: 'load' })
    const end = Date.now() + 30_000
    let quiet = Date.now()
    while (Date.now() - quiet < 500) {
      if (open.size > 0) quiet = Date.now()
      if (Date.now() > end) throw new Error(`${url}: requests still open after 30 s`)
      await new Promise((resolve) => setTimeout(resolve, 50))
    }
  } finally {
    page.off('request', started)
    page.off('requestfinished', ended)
    page.off('requestfailed', ended)
  }
}

/** A state with `host` opens under pai.test, a name that resolves nowhere: the
 *  context routes that origin's requests to the stub on 127.0.0.1 (64 LO2b). */
async function routeHostName(ctx, base) {
  const port = new URL(base).port
  await ctx.route(`http://pai.test:${port}/**`, async (r) => {
    await r.fulfill({
      response: await r.fetch({ url: r.request().url().replace('pai.test', '127.0.0.1') }),
    })
  })
}

/** The origin a state's page opens at: its `host` name, else the stub's base. */
function pageBase(base, state) {
  return state.host === true ? `http://pai.test:${new URL(base).port}` : base
}

/** The page wider than its viewport: the one line the text pass reads. */
async function sideways(page, width) {
  const scrollWidth = await page.evaluate(
    () => document.documentElement.scrollWidth,
  )
  if (scrollWidth > width) {
    return [`overflow: scrollWidth ${scrollWidth} > ${width}`]
  }
  return []
}

/** What is wrong with the page as it stands: the axe rule ids, a wide page.
 *
 * A `target-size` node is left out of the report when all three hold, read in
 * the page (brief 76, 76 UB.6): its own box is at least 24 by 24 px, its
 * `target-size` check's message is `partiallyObscured`, and it holds at least
 * one related node, every one of them inside the sticky Save bar. The "at
 * least one" part fails closed: `[].every(...)` is true, so an empty list
 * alone would drop a node with no covering node at all. A control slides
 * partly under the bar at some scroll positions and one scroll brings it
 * whole, so the overlap is not the page's defect; the node's second
 * `target-offset` message goes with it. Every other node is reported, and so
 * is every other rule; the count of a rule reads the nodes kept. */
async function problems(page, width) {
  const found = []
  const report = await new AxeBuilder({ page }).withTags(TAGS).analyze()
  const lines = []
  for (const v of report.violations) {
    let nodes = v.nodes
    if (v.id === 'target-size') {
      // The decision is the pure fe/ux/obscured.js function (its header holds
      // the three conditions); the page answers the selectors, one
      // querySelector each: every node's own target and its checks' covering
      // targets (each a target array whose LAST element is the element's own
      // selector), the box each reads and whether it lies inside the sticky
      // Save bar. A target whose last element is not a string is one no
      // querySelector can resolve; it is not asked for and the function fails
      // closed on it.
      const lastOf = (target) =>
        Array.isArray(target) && typeof target[target.length - 1] === 'string'
          ? target[target.length - 1]
          : null
      const selectors = new Set()
      for (const n of v.nodes) {
        const own = lastOf(n.target)
        if (own !== null) selectors.add(own)
        for (const c of n.any ?? [])
          for (const r of c.relatedNodes ?? []) {
            const sel = lastOf(r.target)
            if (sel !== null) selectors.add(sel)
          }
      }
      const facts = await page.evaluate(
        (sels) => {
          const out = {}
          for (const sel of sels) {
            const el = document.querySelector(sel)
            if (el === null) {
              out[sel] = null
              continue
            }
            const box = el.getBoundingClientRect()
            out[sel] = {
              width: box.width,
              height: box.height,
              inSaveBar: el.closest('.save-bar') !== null,
            }
          }
          return out
        },
        [...selectors],
      )
      const dropped = new Set(
        v.nodes.filter((n) =>
          coveredOnlyBySaveBar(n, (sel) => facts[sel] ?? null),
        ),
      )
      nodes = v.nodes.filter((n) => !dropped.has(n))
    }
    if (nodes.length > 0) lines.push(`${v.id} x${nodes.length}`)
  }
  if (lines.length > 0) {
    found.push('axe: ' + lines.join(' '))
  }
  found.push(...(await sideways(page, width)))
  return found
}

// The bff's Content-Security-Policy (stub.py sends it on every reply). A
// context that is not bypassing it records each violation of every document it
// opens in window.__csp; a state's violations are read and cleared after it.
async function watchCsp(ctx) {
  await ctx.addInitScript(() => {
    window.__csp = []
    document.addEventListener('securitypolicyviolation', (e) => {
      window.__csp.push(`${e.violatedDirective} blocked ${e.blockedURI || 'inline'}`)
    })
  })
}

/** The violations the page has recorded since the last read, as lines. */
async function cspFound(page) {
  const seen = await page.evaluate(() => (window.__csp || []).splice(0))
  return seen.map((v) => `CSP violation: ${v}`)
}

/** The computed background of body in one theme, on the Overview page. */
async function bodyBackground(browser, theme, base, name, lines) {
  const ctx = await browser.newContext({
    viewport: { width: WIDTHS[0], height: HEIGHT },
    colorScheme: theme,
  })
  try {
    await watchCsp(ctx)
    const page = await ctx.newPage()
    await page.goto(`${base}/#/`, { waitUntil: 'networkidle' })
    const found = await cspFound(page)
    if (found.length > 0) lines.push(`${name} ${theme} page: ${found.join('; ')}`)
    return await page.evaluate(
      () => getComputedStyle(document.body).backgroundColor,
    )
  } finally {
    await ctx.close()
  }
}

/** What the stored choice left on the page: the attribute the app wrote, the
 *  button's pressed state, and the body background, which must be the chosen
 *  scheme's and not the OS's. `background` is what this browser paints for that
 *  scheme with nothing stored. */
async function chosen(page, other, background) {
  const seen = await page.evaluate(() => ({
    attr: document.documentElement.dataset.theme ?? '',
    pressed:
      document.querySelector('.theme-switch')?.getAttribute('aria-pressed') ??
      '',
    body: getComputedStyle(document.body).backgroundColor,
  }))
  const want = String(other === 'dark')
  const found = []
  if (seen.attr !== other) {
    found.push(`data-theme: "${seen.attr}" (expected "${other}")`)
  }
  if (seen.pressed !== want) {
    found.push(`aria-pressed: "${seen.pressed}" (expected "${want}")`)
  }
  if (seen.body !== background) {
    found.push(`body background: ${seen.body} (expected ${background})`)
  }
  return found
}

/** The page of a state with `clock: true` (brief 63 section 5): a context of
 *  its own with the options of the pass, Playwright's clock installed before
 *  the state loads. The clock goes into the whole context (its init scripts),
 *  so in the shared one it would reach every later state. Close it with
 *  `page.context().close()`. */
async function clockPage(browser, options) {
  const ctx = await browser.newContext(options)
  if (options.bypassCSP !== true) await watchCsp(ctx)
  const page = await ctx.newPage()
  await page.clock.install()
  return page
}

/** The text pass: every state, at TEXT_WIDTH in TEXT_THEME, once per mode. The
 *  mode's CSS is added after the page settles, and only its scrollWidth is
 *  read. One line per state with something to say, naming its mode. Every wait
 *  is bounded like the main pass's (step 21), through the same strike guard. */
async function textPass(browser, name, base, lines, guard, selected, shard) {
  // The 200 % and 1.4.12 passes inject their CSS with addStyleTag, an inline
  // style the policy refuses: they bypass it, and the other contexts collect
  // what the policy refuses.
  const ctx = await withBound(
    () =>
      browser.newContext({
        viewport: { width: TEXT_WIDTH, height: HEIGHT },
        colorScheme: TEXT_THEME,
        bypassCSP: true,
      }),
    STATE_MS,
    'browser context',
  ).catch((e) => {
    say(lines, `${name} text: ${firstLine(e)}; the text pass is not run`)
    return null
  })
  if (ctx === null) return
  try {
    await routeHostName(ctx, base)
    const shared = await withBound(
      () => ctx.newPage(),
      STATE_MS,
      'the page',
    ).catch((e) => {
      say(lines, `${name} text: ${firstLine(e)}; the text pass is not run`)
      return null
    })
    if (shared === null) return
    for (const [mode, css] of TEXT_MODES) {
      for (const [index, state] of selected.entries()) {
        if (guard.count >= STRIKES) return
        const at = Date.now()
        const where = `${name} ${TEXT_WIDTH}px ${TEXT_THEME} ${mode}`
        let found
        try {
          found = await withBound(async () => {
            const page = state.clock
              ? await clockPage(browser, {
                  viewport: { width: TEXT_WIDTH, height: HEIGHT },
                  colorScheme: TEXT_THEME,
                  bypassCSP: true,
                })
              : shared
            const f = await load(page, state, base)
            f.push(...(await menuOpened(page, state)))
            const missing = await rendered(page, state)
            if (missing !== null) {
              f.push(missing)
            } else {
              f.push(...(await clicked(page, state)))
              f.push(...(await opened(page, state)))
              f.push(...(await openedChain(page, state)))
              f.push(...(await hovered(page, state)))
              f.push(...(await focused(page, state)))
              f.push(...(await pointed(page, state)))
              f.push(...(await keyed(page, state, TEXT_WIDTH)))
              await sleep(SETTLE_MS)
              await page.addStyleTag({ content: css })
              await sleep(TEXT_SETTLE_MS)
              f.push(...(await sideways(page, TEXT_WIDTH)))
              if (state.textProbe !== undefined)
                f.push(...(await TEXT_PROBES[state.textProbe](page)))
            }
            if (state.clock) await page.context().close()
            return f
          }, STATE_MS, 'the state')
          guard.count = 0
        } catch (e) {
          if (guard.fail(e, `${where} ${state.name}`)) return
        }
        console.log(
          `progress: ${shard} ${where} ${index + 1}/${selected.length} ${state.name} ${Date.now() - at}ms${found === undefined ? ' failed' : ''}`,
        )
        if (found !== undefined && found.length > 0) {
          say(lines, `${where} ${state.name}: ${found.join('; ')}`)
        }
      }
    }
  } finally {
    await withBound(() => ctx.close(), CLOSE_MS, 'context close').catch(
      () => {},
    )
  }
}

/** Proves once per browser that the collector fires: an inline style element
 *  injected into a watched page is one `style-src` violation. None means the
 *  collector is blind, and the check could not fail on CSP: a line says so. */
async function proveCspCollector(browser, name, base, lines) {
  const ctx = await browser.newContext({
    viewport: { width: WIDTHS[0], height: HEIGHT },
  })
  try {
    await watchCsp(ctx)
    const page = await ctx.newPage()
    await page.goto(`${base}/#/`, { waitUntil: 'networkidle' })
    await page.evaluate(() => {
      const style = document.createElement('style')
      style.textContent = 'main { color: inherit }'
      document.head.appendChild(style)
    })
    await sleep(TEXT_SETTLE_MS)
    const found = await cspFound(page)
    if (!found.some((line) => line.includes('style-src'))) {
      lines.push(
        `${name}: the CSP collector saw no style-src violation of an injected inline style: the check cannot fail on CSP`,
      )
    }
  } finally {
    await ctx.close()
  }
}

/** Every width, theme, choice and state in one browser; one line per failing
 *  state, its theme tag `light+dark` when a choice is stored. The text pass
 *  runs last and names its mode. */
async function check(browser, name, base, lines, selected, shard) {
  // The strike guard of step 21: every failure of this browser (a state, a
  // context, a page) goes through `fail`, which records the line and, on the
  // STRIKES-th in a row, says the browser is left. A success resets the count.
  const guard = {
    count: 0,
    fail(e, where) {
      if (++this.count >= STRIKES) {
        say(
          lines,
          `${name}: the browser stopped answering (${firstLine(e)}); its remaining states are not run`,
        )
      } else {
        say(lines, `${where}: ${firstLine(e)}`)
      }
      return this.count >= STRIKES
    },
  }
  // The dark scheme has to reach the page: index.css sets --bg under
  // prefers-color-scheme, so body's background differs between the themes.
  // The setup is bounded as a whole (step 21): it opens three pages, and a
  // browser that will not open a page at all (the WebKit hang of 2026-12-15)
  // fails here, once, and its states are not run.
  let light, dark
  try {
    ;({ light, dark } = await withBound(
      async () => {
        await proveCspCollector(browser, name, base, lines)
        const l = await bodyBackground(browser, 'light', base, name, lines)
        const d = await bodyBackground(browser, 'dark', base, name, lines)
        return { light: l, dark: d }
      },
      SETUP_MS,
      'setup',
    ))
  } catch (e) {
    say(lines, `${name}: ${firstLine(e)}; its states are not run`)
    return
  }
  if (light === dark) {
    say(
      lines,
      `${name} theme: dark did not change the page (body background ${dark}, as in light)`,
    )
  }
  outer: for (const width of WIDTHS) {
    for (const theme of THEMES) {
      // The scheme a stored choice goes against, and what this browser paints
      // for it with nothing stored.
      const other = theme === 'light' ? 'dark' : 'light'
      const otherBackground = other === 'dark' ? dark : light
      for (const choice of CHOICES) {
        if (guard.count >= STRIKES) break outer
        const stored = choice !== null
        const states = stored
          ? selected.filter((s) => CHOICE_STATES.includes(s.name))
          : selected
        if (states.length === 0) continue
        const tag = stored ? `${theme}+${other}` : theme
        const ctx = await withBound(
          () =>
            browser.newContext({
              viewport: { width, height: HEIGHT },
              colorScheme: theme,
            }),
          STATE_MS,
          'browser context',
        ).catch((e) => {
          guard.fail(e, `${name} ${width}px ${tag}`)
          return null
        })
        if (ctx === null) {
          if (guard.count >= STRIKES) break outer
          continue
        }
        try {
          await watchCsp(ctx)
          await routeHostName(ctx, base)
          // The choice is in localStorage before the page opens, so the app
          // reads it at its own start and the button shows it pressed.
          if (stored) {
            await ctx.addInitScript((v) => {
              try {
                localStorage.setItem('pai-theme', v)
              } catch {}
            }, other)
          }
          const shared = await withBound(
            () => ctx.newPage(),
            STATE_MS,
            'the page',
          ).catch((e) => {
            guard.fail(e, `${name} ${width}px ${tag}`)
            return null
          })
          if (shared === null) {
            if (guard.count >= STRIKES) break outer
            continue
          }
          for (const [index, state] of states.entries()) {
            if (guard.count >= STRIKES) break outer
            const at = Date.now()
            const where = `${name} ${width}px ${tag} ${state.name}`
            let found
            try {
              found = await withBound(async () => {
                const page = state.clock
                  ? await clockPage(browser, {
                      viewport: { width, height: HEIGHT },
                      colorScheme: theme,
                    })
                  : shared
                const f = await load(page, state, base)
                f.push(...(await menuOpened(page, state)))
                const missing = await rendered(page, state)
                if (missing !== null) {
                  f.push(missing)
                } else {
                  // The clicks run on the rendered page, before the settle: the
                  // page at rest is read with them done.
                  f.push(...(await clicked(page, state)))
                  f.push(...(await opened(page, state)))
                  f.push(...(await openedChain(page, state)))
                  f.push(...(await hovered(page, state)))
                  f.push(...(await focused(page, state)))
                  f.push(...(await pointed(page, state)))
                  f.push(...(await keyed(page, state, width)))
                  await sleep(SETTLE_MS)
                  f.push(...(await probed(page, state, width)))
                  f.push(...(await problems(page, width)))
                  if (width === 320) f.push(...(await barTall(page, state)))
                  if (stored) {
                    f.push(...(await chosen(page, other, otherBackground)))
                  }
                }
                f.push(...(await cspFound(page)))
                if (state.clock) await page.context().close()
                return f
              }, STATE_MS, 'the state')
              guard.count = 0
            } catch (e) {
              if (guard.fail(e, where)) break outer
            }
            console.log(
              `progress: ${shard} ${where} ${index + 1}/${states.length} ${Date.now() - at}ms${found === undefined ? ' failed' : ''}`,
            )
            if (found !== undefined && found.length > 0) {
              say(lines, `${where}: ${found.join('; ')}`)
            }
          }
        } finally {
          await withBound(() => ctx.close(), CLOSE_MS, 'context close').catch(
            () => {},
          )
        }
      }
    }
  }
  if (guard.count < STRIKES) {
    await textPass(browser, name, base, lines, guard, selected, shard)
  }
}

async function main() {
  if (!existsSync(path.join(DIST, 'index.html'))) {
    console.log(`no web UI in ${DIST}: run npm --prefix fe run build first`)
    return 1
  }
  // The selection is read before anything starts: a bad value ends the run here.
  let browsers, selected, shards
  try {
    selected = selectStates(STATES, process.env.UX_STATES)
    browsers = selectBrowsers(process.env.UX_BROWSERS)
    shards = selectShards(process.env.UX_SHARDS)
  } catch (e) {
    console.log(firstLine(e))
    return 1
  }
  // One worker per browser and shard: its own stub (the stub's /__set state is
  // shared, so two pages on one stub would race), its own browser and its own
  // share of the states. Every worker runs at the same time. A shard with no
  // state is not started.
  const parts = deal(selected, shards).filter((part) => part.length > 0)
  const workers = browsers.flatMap((name) =>
    parts.map((part, i) => ({
      name,
      states: part,
      shard: `shard ${i + 1}/${parts.length}`,
      lines: [],
      started: false,
    })),
  )
  const stubs = new Set()
  const browsersOpen = new Set()
  const killStubs = () => {
    for (const stub of stubs) stub.kill()
  }
  // Each open browser is closed within CLOSE_MS. A close that throws or hangs is
  // left behind: the report and the exit still run.
  const closeBrowsers = () =>
    Promise.allSettled(
      [...browsersOpen].map((browser) =>
        withBound(() => browser.close(), CLOSE_MS, 'browser close'),
      ),
    )
  const printReport = () => {
    const found = [...new Set(workers.flatMap((w) => w.lines))].sort()
    for (const line of found) console.log(line)
    printSummary(found.length)
  }
  const printSummary = (failing) => {
    const ran = browsers.filter((name) =>
      workers.some((w) => w.name === name && w.started),
    )
    const skipped = browsers.filter((name) => !ran.includes(name))
    const choices = selected.filter((s) => CHOICE_STATES.includes(s.name))
    const plain = WIDTHS.length * THEMES.length * selected.length
    const stored = WIDTHS.length * THEMES.length * choices.length
    const text = TEXT_MODES.length * selected.length
    console.log(
      `summary: browsers ${ran.join(' ') || 'none'}${
        skipped.length ? ` (skipped: ${skipped.join(' ')})` : ''
      }; ${selected.length} states x ${WIDTHS.length} widths x ${
        THEMES.length
      } themes = ${plain}, plus the ${
        choices.length
      } stored-choice states and the ${TEXT_MODES.length} text modes x ${
        selected.length
      } states = ${plain + stored + text} per browser; ${failing} failing`,
    )
    if (ran.length === 0) {
      console.log('no browser started: nothing was checked')
    }
  }
  for (const signal of ['SIGINT', 'SIGTERM']) {
    process.on(signal, () => {
      killStubs()
      closeBrowsers().then(() => {
        printReport()
        process.exit(1)
      })
    })
  }
  const runWorker = async (w) => {
    let stub = null
    let browser = null
    try {
      stub = spawn('python3', ['-I', path.join(__dirname, 'stub.py'), DIST, '0'], {
        stdio: ['ignore', 'pipe', 'inherit'],
      })
      stubs.add(stub)
      let base
      try {
        base = `http://127.0.0.1:${await stubPort(stub)}`
      } catch (e) {
        say(w.lines, `stub bff ${w.name}: ${firstLine(e)}; its states are not run`)
        return
      }
      console.log(`stub bff ${w.name}: ${base}`)
      try {
        browser = await pw[w.name].launch({
          timeout: LAUNCH_MS,
          // WebKit on this node segfaults in the system libatk-bridge during
          // the automation session's a11y init (kernel: "segfault at 18 ...
          // in libatk-bridge-2.0.so.0.0.0[+0x11778]", dmesg 2026-12-15; the
          // pw_run.sh "Segmentation fault (core dumped)" line and the hung
          // newPage: build/ux-review/s24/repro-plain.txt). NO_AT_BRIDGE=1 is
          // ATK's own opt-out and makes the minimal repro green (repro.js).
          // The check reads no OS a11y tree (axe runs in the page), so the
          // bridge is dead weight here. Only WebKit loads it.
          ...(w.name === 'webkit'
            ? { env: { ...process.env, NO_AT_BRIDGE: '1' } }
            : {}),
        })
      } catch (e) {
        say(w.lines, `${w.name} ${w.shard}: did not start (${firstLine(e)})`)
        return
      }
      browsersOpen.add(browser)
      w.started = true
      try {
        await check(browser, w.name, base, w.lines, w.states, w.shard)
      } catch (e) {
        // One throw in one worker must not lose what the others produced: the
        // failing line is recorded like a finding and the run goes on.
        say(w.lines, `${w.name}: check threw: ${firstLine(e)}`)
      } finally {
        // A browser that will not close must not hold the summary: the bound
        // lets the run end. A browser left by a hung close is the engine's own
        // process, headless and stubless once the stubs die.
        await withBound(() => browser.close(), CLOSE_MS, 'browser close').catch(
          () => {},
        )
        browsersOpen.delete(browser)
      }
    } finally {
      if (stub !== null) {
        stub.kill()
        stubs.delete(stub)
      }
    }
  }
  let code = 1
  try {
    await Promise.all(workers.map(runWorker))
    const started = workers.some((w) => w.started)
    const failing = workers.some((w) => w.lines.length > 0)
    code = started && !failing ? 0 : 1
  } finally {
    killStubs()
    await closeBrowsers()
    printReport()
  }
  return code
}

main().then(
  (code) => process.exit(code),
  (e) => {
    console.log(e.stack || String(e))
    process.exit(1)
  },
)
