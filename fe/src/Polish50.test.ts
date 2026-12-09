// Brief 50 (fe/briefs/50-download-and-picker-polish.md), slice CM7f: the
// stylesheet pins of the download panel, the sidecar lines and the picker
// boxes, read as text (jsdom applies no sheet). "50.n" names the criterion.
// The cascade winner is pinned by specificity (test/css.ts), never by the last
// rule in the file. The geometry itself is the UX check's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { beats, declOf, parts, rulesOf, type Rule } from './test/css.ts'

const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
const top = rulesOf(css).filter((r) => !r.inAt)

/** The top-level rules with a selector part that matches `re`. */
function rulesWith(re: RegExp): Rule[] {
  return top.filter((r) => parts(r.selector).some((p) => re.test(p)))
}

// ── 50.2: the sidecar lines of the quant group ──────────────────────────

test('50.2: a rule of the quants fieldset gives its muted sidecar lines flex-basis 100% and overflow-wrap anywhere', () => {
  const rules = rulesWith(/hf-quants/).filter(
    (r) =>
      declOf(r.body, 'flex-basis') === '100%' &&
      declOf(r.body, 'overflow-wrap') === 'anywhere',
  )
  expect(rules.length, 'a rule with both declarations').toBeGreaterThan(0)
})

// ── 50.5: the panel is on the card surface ──────────────────────────────

test('50.5: .download-panel has the card background, the card radius and a 1px transparent border; its padding and margin stay', () => {
  const rules = top.filter((r) => parts(r.selector).includes('.download-panel'))
  expect(rules.length, 'one top-level .download-panel rule').toBe(1)
  const body = rules[0]!.body
  expect(
    declOf(body, 'background') ?? declOf(body, 'background-color'),
    'the card surface',
  ).toBe('var(--bg)')
  expect(declOf(body, 'border-radius'), 'the card radius').toBe(
    'var(--radius-card)',
  )
  expect(declOf(body, 'border'), 'a transparent border').toMatch(
    /^1px( solid)? transparent$/,
  )
  expect(declOf(body, 'padding'), 'the padding is unchanged').toBe(
    'var(--space-4)',
  )
  expect(declOf(body, 'margin-bottom'), 'the margin is unchanged').toBe(
    'var(--space-4)',
  )
})

// ── 50.6: the bar has a visible track and an accent fill ────────────────

/** The joined bodies of the top-level rules whose selector part matches `re`. */
function bodyOf(re: RegExp): string {
  const bodies = rulesWith(re).map((r) => r.body)
  expect(bodies.length, `a rule for ${re}`).toBeGreaterThan(0)
  return bodies.join(';')
}

test('50.6: the panel progress is drawn without the native look, with a fully rounded --line track and an --accent fill', () => {
  const bar = bodyOf(/^\.download-panel progress$/)
  expect(
    declOf(bar, 'appearance') ??
      declOf(bar, '-webkit-appearance') ??
      declOf(bar, '-moz-appearance'),
    'no native appearance',
  ).toBe('none')
  expect(declOf(bar, 'border'), 'no border').toMatch(/^(none|0)$/)
  expect(declOf(bar, 'border-radius'), 'fully rounded').toMatch(
    /^(999px|9999px|50%|var\(--radius-pill\))$/,
  )
  expect(
    declOf(bar, 'background') ?? declOf(bar, 'background-color'),
    'the --line track on the element',
  ).toBe('var(--line)')
  expect(
    declOf(
      bodyOf(/^\.download-panel progress::-webkit-progress-bar$/),
      'background',
    ),
    'the WebKit track',
  ).toBe('var(--line)')
  expect(
    declOf(
      bodyOf(/^\.download-panel progress::-webkit-progress-value$/),
      'background',
    ),
    'the WebKit fill',
  ).toBe('var(--accent)')
  expect(
    declOf(
      bodyOf(/^\.download-panel progress::-moz-progress-bar$/),
      'background',
    ),
    'the Firefox fill',
  ).toBe('var(--accent)')
})

test('50.6: an indeterminate bar draws its Firefox fill transparent, so only the track shows', () => {
  const fill = bodyOf(
    /^\.download-panel progress:(indeterminate|not\(\[value\]\))::-moz-progress-bar$/,
  )
  expect(declOf(fill, 'background'), 'no fill').toBe('transparent')
})

// ── 50.6 review D2: the track and the fill are pill-shaped ──────────────

test('50.6 review D2: the WebKit track and fill of the panel bar take the pill radius', () => {
  expect(
    declOf(
      bodyOf(/^\.download-panel progress::-webkit-progress-bar$/),
      'border-radius',
    ),
    'the track radius',
  ).toBe('var(--radius-pill)')
  expect(
    declOf(
      bodyOf(/^\.download-panel progress::-webkit-progress-value$/),
      'border-radius',
    ),
    'the fill radius',
  ).toBe('var(--radius-pill)')
})

// ── 50.2 review D3: the two sidecar lines sit --space-2 apart ───────────

test('50.2 review D3: the second sidecar line adds no margin of its own, so the quant field row gap (--space-2) is the only space between the two lines', () => {
  const base = top.filter((r) => parts(r.selector).includes('.field-control'))
  expect(
    base.some(
      (r) => declOf(r.body, 'gap')?.split(/\s+/)[0] === 'var(--space-2)',
    ),
    'the field row gap is --space-2',
  ).toBe(true)
  const between = top.filter((r) =>
    parts(r.selector).some((p) => /hf-quants/.test(p) && /\+\s*p/.test(p)),
  )
  expect(
    between.length,
    'a rule for a line after a line in the quant group',
  ).toBeGreaterThan(0)
  expect(
    between.some((r) =>
      ['0', '0px'].includes(declOf(r.body, 'margin-top') ?? ''),
    ),
    'the following line has no margin-top',
  ).toBe(true)
})

// ── 50.9: room above the held-key notice ────────────────────────────────

test('50.9: a p.notice that opens a source picker has margin-top var(--space-3)', () => {
  const rules = top.filter((r) =>
    parts(r.selector).some((p) => /notice/.test(p) && /source-picker/.test(p)),
  )
  expect(
    rules.length,
    'a rule for the notice above the picker',
  ).toBeGreaterThan(0)
  expect(
    rules.some((r) => declOf(r.body, 'margin-top') === 'var(--space-3)'),
    'the margin-top',
  ).toBe(true)
})

// ── 50.10: the changed bar reaches a filled status line ─────────────────

test('50.10: a filled status line of a changed picker moves the bar end to its bottom, and that rule beats the inset; the empty line keeps the inset', () => {
  const base = top.filter((r) =>
    parts(r.selector).includes('.source-picker.changed::before'),
  )
  expect(base.length, 'the base bar rule').toBe(1)
  expect(declOf(base[0]!.body, 'inset-block'), 'the empty inset').toBe(
    'var(--space-3)',
  )
  const filled = top.flatMap((r) =>
    parts(r.selector)
      .filter(
        (p) =>
          /source-picker\.changed/.test(p) &&
          /:has\(/.test(p) &&
          /status/.test(p) &&
          /:not\(:empty\)/.test(p) &&
          /::before$/.test(p),
      )
      .filter(
        () =>
          declOf(r.body, 'inset-block-end') === '0' ||
          declOf(r.body, 'bottom') === '0',
      )
      .map((p) => p),
  )
  expect(
    filled.length,
    'a rule that ends the bar at a filled status line',
  ).toBeGreaterThan(0)
  expect(
    beats(filled[0]!, '.source-picker.changed::before'),
    'it beats the base bar rule',
  ).toBe(true)
})
