// The fe's text lives in strings/en_US.json, linked from the code by key,
// as the repo's rule "No user-visible text in the code" asks.
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import ts from 'typescript'
import { expect, test } from 'vitest'
import strings from './strings/en_US.json'
import { t } from './strings.ts'

const SRC = join(import.meta.dirname, '.')

/** Every source file of the page, without the tests. */
function sources(): { name: string; text: string }[] {
  return readdirSync(SRC, { recursive: true, encoding: 'utf8' })
    .filter((f) => /\.tsx?$/.test(f) && !/\.test\.tsx?$/.test(f))
    .map((name) => ({ name, text: readFileSync(join(SRC, name), 'utf8') }))
}

/**
 * The literal text written between JSX tags in `source` (a .tsx file), trimmed:
 * the JsxText nodes holding a letter. Parsed with the TypeScript compiler, so
 * generics (`useRef<A>(null)`), comparisons (`a > 1`) and arrows (`=>`) in plain
 * code are never taken for text, and `{expressions}` are not text.
 */
function jsxText(name: string, source: string): string[] {
  const file = ts.createSourceFile(
    name,
    source,
    ts.ScriptTarget.Latest,
    true,
    ts.ScriptKind.TSX,
  )
  const found: string[] = []
  const visit = (node: ts.Node) => {
    if (ts.isJsxText(node) && /[A-Za-z]/.test(node.text))
      found.push(node.text.trim())
    ts.forEachChild(node, visit)
  }
  visit(file)
  return found
}

// ── Failure paths first ─────────────────────────────────────────────────

test('a missing key shows as itself, as in pai-core', () => {
  expect(t('no-such-key')).toBe('no-such-key')
})

test('a missing value leaves its placeholder, other braces stay', () => {
  expect(t('version-label')).toBe('Version {0}')
})

// ── What it does ────────────────────────────────────────────────────────

// Brief 11 (fe/briefs/11-resource-refusals.md): the two resource refusals of a
// model profile, each in its own key. The expected text is the brief's, between
// the outer double quotes, backticks included, so the strings file carries it
// exactly (the value the code links by key, never text in the code).

test('11 M1.1 (as 30 N1.1 and N3.1 amend it): en_US.json holds api-model-profile-over-memory with exactly the text of brief 30 section 3b', () => {
  const table: Record<string, string> = strings
  expect(table['api-model-profile-over-memory'], 'the text of the key').toBe(
    '{0} does not fit the GPU memory of instance {1}: it needs {2} MiB, the GPUs of its server profile have {3} MiB. Lower its Context size or pick a smaller K-cache type or V-cache type (on its page in the instance profile), or let the server profile use more GPUs.',
  )
})

// Brief 30 (fe/briefs/30-not-converged.md) section 1: the texts of an instance
// whose settings did not apply. The English is the brief's, verbatim.
test('30 N1.1: en_US.json holds the four texts of brief 30 section 1 that section 3b keeps, each under its key', () => {
  const table: Record<string, string> = strings
  expect({
    'unfit-tile': table['unfit-tile'],
    'unfit-instance': table['unfit-instance'],
    'unfit-row': table['unfit-row'],
    'unfit-other': table['unfit-other'],
  }).toEqual({
    'unfit-tile': 'Latest settings not applied',
    'unfit-instance':
      'The latest settings of this instance are not applied. {0}',
    'unfit-row': '{0}: its latest settings are not applied. {1}',
    'unfit-other': 'The reason is {0}.',
  })
})

// Brief 30 section 3b (N3 wins over N1 and N2): the texts it changes or adds.
test('30 N3.1: en_US.json holds the texts of brief 30 section 3b, each under its key', () => {
  const table: Record<string, string> = strings
  expect({
    'unfit-bar': table['unfit-bar'],
    'unfit-profile-link': table['unfit-profile-link'],
    'save-saved-unfit': table['save-saved-unfit'],
    'api-load-on-startup-over-max': table['api-load-on-startup-over-max'],
    'api-load-on-startup-unlimited': table['api-load-on-startup-unlimited'],
    'api-model-profile-device-outside':
      table['api-model-profile-device-outside'],
  }).toEqual({
    'unfit-bar': 'Not applied to: {0}.',
    'unfit-profile-link': 'Open its instance profile',
    'save-saved-unfit': 'Saved, but not applied to this instance.',
    'api-load-on-startup-over-max':
      '{0} enabled model profiles would load on startup, but the server loads at most {1} models at once (Max models) and would not start. Turn Load on startup off on another one, or raise Max models.',
    'api-load-on-startup-unlimited':
      '{0} enabled model profile(s) would load on startup with Max models = 0, which llama-server rejects at startup (it reads 0 as a limit there, not as unlimited). Set Max models to at least {0}, or turn Load on startup off.',
    'api-model-profile-device-outside':
      "{2} = {3} names a GPU outside the GPUs of {1}'s server profile, so model profile {0} may not use it. Pick one of those GPUs, or let the server profile use more first.",
  })
})

test('11 M1.10: en_US.json holds api-model-profile-model-missing with exactly the text of brief 11 section 7', () => {
  const table: Record<string, string> = strings
  expect(table['api-model-profile-model-missing'], 'the text of the key').toBe(
    '`{0}` names a model file that is not there: `{2}` is missing for instance `{1}`. Put the file at that path on the server machine, or change the Model file on this page.',
  )
})

test('placeholders are filled by position', () => {
  expect(t('version-label', '2.99.0')).toBe('Version 2.99.0')
})

test('every key the code uses has a value, and every value is used', () => {
  const used = new Set<string>()
  for (const { text } of sources()) {
    for (const m of text.matchAll(/\bt\(\s*'([^']+)'/g)) used.add(m[1]!)
  }
  const defined = new Set(Object.keys(strings))
  expect(
    [...used].filter((k) => !defined.has(k)),
    'keys with no value',
  ).toEqual([])
  expect(
    [...defined].filter((k) => !used.has(k)),
    'values no code uses',
  ).toEqual([])
})

test('the JSX text check catches literal text and nothing else', () => {
  // Literal text between tags is caught.
  expect(jsxText('a.tsx', 'const a = <p>Hello</p>')).toEqual(['Hello'])
  expect(
    jsxText('b.tsx', 'const b = <button type="button">Save</button>'),
  ).toEqual(['Save'])
  expect(jsxText('c.tsx', "const c = <p>{t('k')} more words</p>")).toEqual([
    'more words',
  ])
  // Plain TypeScript between two tags is not text.
  const code = [
    'function C(x: Set<string>, items: { ok: boolean }[]) {',
    '  const a = useRef<HTMLElement>(null)',
    '  const b = useRef<HTMLDivElement>(null)',
    '  const many = x.size > 1',
    '  if (many) return (<table ref={a}></table>)',
    '  const kept = items.filter((i) => i.ok)',
    '  return <p ref={b}>{kept.length}</p>',
    '}',
  ].join('\n')
  expect(jsxText('d.tsx', code)).toEqual([])
  // Expressions, whitespace and punctuation are not text.
  expect(
    jsxText('e.tsx', "const e = <p>\n  {t('k')} : {'CUDA'}\n</p>"),
  ).toEqual([])
})

const table: Record<string, string> = strings

test('TW139.1: the six texts are worded so they are true on every OS', () => {
  const wanted: Record<string, string> = {
    'settings-gateway-restart-failed':
      "Saved, but restarting the gateway failed. The web service's log says why: Settings > System, Show web service log.",
    'settings-gateway-service-failed':
      "The service manager refused to change the gateway. The web service's log says why: Settings > System, Show web service log.",
    'settings-gateway-failed':
      'The gateway did not start. Its log says why: use Show log on this page. Fix the cause, then switch it off and on again.',
    'settings-gateway-failed-note':
      'The gateway has failed and is not running. Its log says why: use Show log on this page. Fix the cause, then switch it off and on again.',
    'boot-hint':
      "Starts llama-server when the system starts, before anyone logs in: the instance's service is enabled.",
    'node-usage-unavailable':
      'Live figures and their history are not available: the observer service did not answer.',
  }
  const got = Object.fromEntries(
    Object.keys(wanted).map((key) => [key, table[key]]),
  )
  expect(got).toEqual(wanted)
})

test('TW139.2: no text names a Linux command or folder', () => {
  const keys = (pattern: RegExp) =>
    Object.keys(table).filter((key) => pattern.test(table[key]!))
  expect(keys(/journal|systemctl|sudo|\/etc\//i)).toEqual([])
  // The one text that gives both systems' paths.
  expect(keys(/\/var\//i)).toEqual(['server-snapshot-folder-hint'])
})

test('no component writes text of its own in JSX', () => {
  const offenders: string[] = []
  for (const { name, text } of sources()) {
    if (!name.endsWith('.tsx')) continue
    for (const literal of jsxText(name, text)) {
      offenders.push(`${name}: ${literal}`)
    }
  }
  expect(offenders).toEqual([])
})
