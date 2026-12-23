// The geometry of the lines of the gateway's tree (brief 132 LT132.9): boxes
// in the svg's own coordinates to the `d` of a path, no React and no DOM. Each
// trunk stands midway between the left edge of the box above and that of the
// box it enters, so no breakpoint is known here.

/** A box as the page lays it out, in the svg's own coordinates. */
export type Box = { x: number; y: number; width: number; height: number }

/** The radius of a corner. */
const R = 12

const midX = (a: Box, b: Box) => (a.x + b.x) / 2
const midY = (b: Box) => b.y + b.height / 2

/** From under Clients down the trunk and round the corner, to the right of
 * the trunk at the node's half height. */
function toNode(clients: Box, node: Box): string {
  const x = midX(clients, node)
  const y = midY(node)
  return `M${x} ${clients.y + clients.height}V${y - R}Q${x} ${y} ${x + R} ${y}`
}

/** The `d` of a path node's line: from Clients to the node. */
export function nodeLine(clients: Box, node: Box): string {
  return `${toNode(clients, node)}L${node.x} ${midY(node)}`
}

/** The `d` of a row's line: from Clients, past its path's node, to the row.
 * The turn into the second trunk lies under the node, which covers it. */
export function rowLine(clients: Box, node: Box, row: Box): string {
  const x = midX(node, row)
  const from = midY(node)
  const to = midY(row)
  return `${toNode(clients, node)}H${x - R}Q${x} ${from} ${x} ${from + R}V${node.y + node.height}V${to - R}Q${x} ${to} ${x + R} ${to}L${row.x} ${to}`
}
