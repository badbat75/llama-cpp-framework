// fe/src/UxBugs76c.test.tsx
// Brief 76 as corrected by the designer after UB76/UB76b
// (fe/briefs/76-ux-bugs.md, UB.6 and UB.7; fe/DESIGN.md 5.2): the axe
// `target-size` filter of ux/check.js. UB76b pinned the filter as the TEXT of
// problems(), which cannot see the defect it was meant to catch: axe-core's
// `node.target` and `relatedNodes[].target` are `CrossTreeSelector[]` (arrays
// of selectors, fe/ux/node_modules/axe-core/axe.d.ts), so problems()'s
// `typeof target === 'string'` test never matched, `el` was always null and
// no node was ever dropped (8 states failed). The decision now lives in the
// pure fe/ux/obscured.js, required here the way check.js requires it, and fed
// axe-shaped nodes.
import { createRequire } from 'node:module'
import { expect, test } from 'vitest'

type Facts = { width: number; height: number; inSaveBar: boolean }
type Resolver = (selector: string) => Facts | null

// check.js and the stub beside it are CommonJS; the test requires the stub
// the same way (a relative ESM import would not type-check: fe/ux/ is outside
// the tsconfigs, and prettier and eslint do not reach it either).
const {
  coveredOnlyBySaveBar,
}: {
  coveredOnlyBySaveBar: (node: unknown, resolve: Resolver) => boolean
} = createRequire(import.meta.url)('../ux/obscured.js')

// One axe violation node of the `target-size` rule as axe-core 4.14
// serialises it: `target` and every `relatedNodes[].target` an array of
// selectors, the check carrying `data` and `relatedNodes`.
function violationNode(
  target: Array<string | string[]>,
  relatedTargets: Array<Array<string | string[]>>,
  data: Record<string, unknown> = {
    messageKey: 'partiallyObscured',
    minSize: 24,
  },
): unknown {
  return {
    html: '<button>Browse files</button>',
    target,
    any: [
      {
        id: 'target-size',
        impact: 'serious',
        message:
          'Target has insufficient size because it is partially obscured',
        data,
        relatedNodes: relatedTargets.map((t) => ({
          html: '<button>Save</button>',
          target: t,
        })),
      },
    ],
    all: [],
    none: [],
  }
}

function resolverWith(facts: Record<string, Facts>): Resolver {
  return (selector) => facts[selector] ?? null
}

// The source picker's Browse button, 117 by 40 px, and a Save bar button
// (the measured case of 76 UB.6: the bar's buttons are the only covers).
const OWN = '.source-picker .secondary'
const BAR = '.save-bar button'
const BAR_FACTS: Facts = { width: 80, height: 40, inSaveBar: true }
const ownFacts = (height = 40): Record<string, Facts> => ({
  [OWN]: { width: 117, height, inSaveBar: false },
  [BAR]: BAR_FACTS,
})

test('76 UB.6: the Save bar alone covers the node, its array-shaped target resolved: the node is dropped', () => {
  const node = violationNode([OWN], [[BAR]])
  expect(coveredOnlyBySaveBar(node, resolverWith(ownFacts()))).toBe(true)
})

test('76 UB.6: a cross-tree pair target takes its last element: the node is dropped', () => {
  const asked: string[] = []
  const resolve: Resolver = (selector) => {
    asked.push(selector)
    return resolverWith(ownFacts())(selector)
  }
  const node = violationNode(['.source-picker', OWN], [[BAR]])
  expect(coveredOnlyBySaveBar(node, resolve)).toBe(true)
  expect(asked).toContain(OWN)
  expect(asked).not.toContain('.source-picker')
})

test('76 UB.6: an empty cover list fails closed: the node is kept', () => {
  const node = violationNode([OWN], [])
  expect(coveredOnlyBySaveBar(node, resolverWith(ownFacts()))).toBe(false)
})

test('76 UB.6: a cover outside the Save bar keeps the node: every, not some', () => {
  const node = violationNode([OWN], [[BAR], ['main .ot-add']])
  const resolve = resolverWith({
    ...ownFacts(),
    'main .ot-add': { width: 32, height: 32, inSaveBar: false },
  })
  expect(coveredOnlyBySaveBar(node, resolve)).toBe(false)
})

test('76 UB.6: a cover the page cannot resolve keeps the node: fails closed', () => {
  const node = violationNode([OWN], [[BAR], ['.gone']])
  expect(coveredOnlyBySaveBar(node, resolverWith(ownFacts()))).toBe(false)
})

test('76 UB.7: a target under 24 px is kept: an on-purpose small control is still reported', () => {
  const node = violationNode([OWN], [[BAR]])
  expect(coveredOnlyBySaveBar(node, resolverWith(ownFacts(16)))).toBe(false)
})

test('76 UB.6: a target-size check without the partiallyObscured messageKey keeps the node', () => {
  const node = violationNode([OWN], [[BAR]], {
    minSize: 24,
    width: 40,
    height: 40,
  })
  expect(coveredOnlyBySaveBar(node, resolverWith(ownFacts()))).toBe(false)
})
