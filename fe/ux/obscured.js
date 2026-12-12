// The target-size decision of brief 76 (76 UB.6), split out of ux/check.js's
// problems() so a unit test can feed it axe-shaped nodes: the decision is
// pure and the page is behind the resolver (fe/src/UxBugs76c.test.tsx feeds
// it; problems() calls it with facts read from the page).

/**
 * True when an axe-core `target-size` violation node is covered only by the
 * sticky Save bar and can be left out of the report (76 UB.6). All three hold
 * together, or the answer is false and the node stays reported (fails
 * closed):
 *
 * (a) the node's own target resolves to a box at least 24 by 24 px;
 * (b) a check of id `target-size` has `data.messageKey` `partiallyObscured`;
 * (c) that check holds at least one related node, and every one of them
 *     resolves to an element inside `.save-bar`.
 *
 * The node is an axe-core violation node (NodeResult,
 * node_modules/axe-core/axe.d.ts), read as it comes out of the report:
 *
 * - `target`, and every `relatedNodes[].target`, is a `CrossTreeSelector[]`:
 *   an array of selectors, never a string (the UB76c defect: problems()
 *   tested `typeof target === 'string'`, so nothing was ever dropped). The
 *   element's selector is the array's LAST element. A string element is the
 *   selector; an array element (a ShadowDomSelector path) is one this page
 *   cannot resolve with a single querySelector, so it fails closed.
 *
 * `resolve` answers one selector against the page: the element's border-box
 * size and whether it lies inside `.save-bar`, or `null` when the selector
 * matches no element:
 *
 *   (selector) => { width, height, inSaveBar } | null
 *
 * @param {object} node an axe-core violation node of the `target-size` rule
 * @param {(selector: string) => {width: number, height: number, inSaveBar: boolean} | null} resolve
 * @returns {boolean}
 */
function coveredOnlyBySaveBar(node, resolve) {
  // (a) the node's own target resolves to a box at least 24 by 24 px.
  const own = lastSelector(node.target)
  if (own === null) return false
  const box = resolve(own)
  if (box === null || !(box.width >= 24 && box.height >= 24)) return false
  // (b) a target-size check that says the target is partially obscured.
  const check = (node.any ?? []).find(
    (c) => c.id === 'target-size' && c.data?.messageKey === 'partiallyObscured',
  )
  if (check === undefined) return false
  // (c) at least one related node, and every one of them inside the bar. An
  // empty list fails closed: it holds no cover of the node at all.
  const covers = check.relatedNodes ?? []
  if (covers.length === 0) return false
  return covers.every((r) => {
    const sel = lastSelector(r.target)
    if (sel === null) return false
    const fact = resolve(sel)
    return fact !== null && fact.inSaveBar
  })
}

/** The selector of a target: the LAST element of its array, the element's
 *  own selector (a cross-tree path reads outside in), or null when the page
 *  cannot resolve it with one querySelector: a target that is not an array,
 *  an empty one, or a last element that is itself an array (a
 *  ShadowDomSelector path). */
function lastSelector(target) {
  if (!Array.isArray(target) || target.length === 0) return null
  const last = target[target.length - 1]
  return typeof last === 'string' ? last : null
}

module.exports = { coveredOnlyBySaveBar }