// U17g (fe/briefs/17-ux-pass.md, "## U17g"): the short fades. One block,
// prefers-reduced-motion: no-preference, holds the sheet's only animation: an
// opacity fade of 150 ms, ease-out, on the four placeholders that mount on
// their own (.skeleton, .skeleton-box, .chip-full, .hint-tip). No transition
// anywhere. Pinned as stylesheet text, as HearthTokens.test.ts does (jsdom
// draws no boxes and runs no animation).
// Brief 132 (LT4c) adds the one exception: the ring of a working row of the
// traffic tree, under the board's data-motion="on", with its own keyframes,
// outside the media block since a user may turn it on.
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

const RULES = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  sel: m[1]!.trim().replace(/\s+/g, ' '),
  body: m[2]!,
  at: m.index ?? 0,
}))

const decls = (body: string): { name: string; value: string }[] =>
  body
    .split(';')
    .filter((d) => d.includes(':'))
    .map((d) => ({
      name: d.slice(0, d.indexOf(':')).trim(),
      value: d
        .slice(d.indexOf(':') + 1)
        .trim()
        .replace(/\s+/g, ' '),
    }))

const FOUR = ['.chip-full', '.hint-tip', '.skeleton', '.skeleton-box']

const RING =
  ".gateway-board[data-motion='on'] .gateway-leaf[data-state='working']::after"

// The one block: its header, and its body between the braces.
const fadeBlock = (): { open: number; close: number; body: string } => {
  const headers = [...CSS.matchAll(/@media[^{]*prefers-reduced-motion[^{]*\{/g)]
  expect(
    headers.length,
    'U17g.1: exactly one prefers-reduced-motion block',
  ).toBe(1)
  const open = headers[0]!.index! + headers[0]![0].length - 1
  let depth = 0
  let close = -1
  for (let i = open; i < CSS.length; i++) {
    if (CSS[i] === '{') depth++
    else if (CSS[i] === '}' && --depth === 0) {
      close = i
      break
    }
  }
  expect(close, 'U17g.1: the block closes').toBeGreaterThan(open)
  return { open, close, body: CSS.slice(open + 1, close) }
}

// The block's own rules, the keyframes' frame taken out so it is not a rule.
const blockRules = () => {
  const body = fadeBlock().body.replace(
    /@keyframes[^{]*\{\s*from\s*\{[^}]*\}\s*\}/g,
    '',
  )
  return [...body.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
    sels: m[1]!
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean),
    body: m[2]!,
  }))
}

test('U17g.1: the only prefers-reduced-motion query is the no-preference one, and it is written exactly so', () => {
  expect(
    CSS.match(/prefers-reduced-motion/g)?.length ?? 0,
    'one motion query in the sheet (no reduce block, no second no-preference one)',
  ).toBe(1)
  const header = [...CSS.matchAll(/@media[^{]*prefers-reduced-motion[^{]*\{/g)]
  expect(
    header.map((h) => h[0].replace(/\s+/g, ' ')),
    'the query is exactly @media (prefers-reduced-motion: no-preference)',
  ).toEqual(['@media (prefers-reduced-motion: no-preference) {'])
})

test("U17g.1: the block holds the fade, the only animation beside brief 132's ring, and no animation-* longhand exists", () => {
  const anim = RULES.flatMap((r) =>
    decls(r.body)
      .filter((d) => /^animation(-|$)/.test(d.name))
      .map((d) => ({ name: d.name, at: r.at, sel: r.sel })),
  )
  expect(
    anim.map((a) => a.name),
    'two animation declarations, written as the shorthand (no animation-name, -duration and so on)',
  ).toEqual(['animation', 'animation'])
  const block = fadeBlock()
  const inside = anim.filter((a) => a.at > block.open && a.at < block.close)
  const outside = anim.filter((a) => !inside.includes(a))
  expect(inside, 'the fade is inside the block').toHaveLength(1)
  expect(
    outside.map((a) => a.sel.replaceAll('"', "'")),
    'the other one is the ring, only under [data-motion="on"]',
  ).toEqual([RING])
})

test('U17g.1: the fade @keyframes is from { opacity: 0 } and nothing else; the one other is the ring’s gateway-breathe', () => {
  expect(
    [...CSS.matchAll(/@keyframes\s+([\w-]+)/g)].map((m) => m[1]).slice(1),
    'two @keyframes in the sheet',
  ).toEqual(['gateway-breathe'])
  const frames = [
    ...CSS.matchAll(
      /@keyframes\s+([\w-]+)\s*\{\s*from\s*\{\s*opacity:\s*0;?\s*\}\s*\}/g,
    ),
  ]
  expect(
    frames.length,
    'its only frame is from { opacity: 0 }: no to, no other property',
  ).toBe(1)
})

test('U17g.1: no transition declaration anywhere in the sheet', () => {
  const moving = RULES.flatMap((r) =>
    decls(r.body)
      .filter((d) => /^transition(-|$)/.test(d.name))
      .map((d) => `${r.sel}: ${d.name}`),
  )
  expect(moving, 'no transition, transition-* in any rule').toEqual([])
  expect(
    CSS.match(/[\s;{]transition(-[a-z-]+)?\s*:/g) ?? [],
    'no transition text outside the parsed rules either',
  ).toEqual([])
})

test('U17g.2: the block selects exactly the four placeholders, each once', () => {
  const sels = blockRules()
    .flatMap((r) => r.sels)
    .sort()
  expect(
    sels,
    'exactly .chip-full, .hint-tip, .skeleton, .skeleton-box',
  ).toEqual([...FOUR].sort())
})

test('U17g.2: each of the four gets 150ms ease-out and a name, with no fill mode, delay or iteration', () => {
  const name = blockRules().flatMap((r) =>
    decls(r.body).filter((d) => d.name === 'animation'),
  )[0]
  const keyframes = fadeBlock().body.match(/@keyframes\s+([\w-]+)/)
  expect(keyframes, 'the keyframes name is readable').not.toBeNull()
  const frame = keyframes![1]!
  expect(name, 'the animation declaration exists').toBeDefined()
  for (const sel of FOUR) {
    const values = blockRules()
      .filter((r) => r.sels.includes(sel))
      .flatMap((r) => decls(r.body).filter((d) => d.name === 'animation'))
      .map((d) => d.value)
    expect(values.length, `${sel}: one animation declaration`).toBe(1)
    expect(
      values[0]!.split(' ').sort(),
      `${sel}: the name, 150ms and ease-out, and nothing else (no fill mode, delay or iteration)`,
    ).toEqual([frame, '150ms', 'ease-out'].sort())
  }
})

test('U17g.2: each of the four placeholders has its class in the source today', () => {
  const dir = import.meta.dirname
  const files = readdirSync(dir)
    .filter((f) => f.endsWith('.tsx') && !f.endsWith('.test.tsx'))
    .map((f) => readFileSync(join(dir, f), 'utf8'))
  for (const cls of FOUR)
    expect(
      files.some((t) => t.includes(`className="${cls.slice(1)}"`)),
      `${cls} is set on a mounted element (U17g targets only what mounts on its own)`,
    ).toBe(true)
})
