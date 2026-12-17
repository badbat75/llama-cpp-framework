// The selection helpers of check.js: UX_STATES (which states), UX_BROWSERS
// (which browsers) and UX_SHARDS (how many workers per browser). An unset or
// empty variable selects everything. A bad value throws before any browser or
// stub starts, naming the item or the variable.
'use strict'

const BROWSERS = ['chromium', 'firefox', 'webkit']
const SHARDS = 4
const SHARDS_MAX = 32

// The comma-separated items of a spec, trimmed; null when the spec is unset or
// empty. A spec of separators only is an error, never an empty selection.
function itemsOf(spec, variable) {
  if (spec === undefined || spec === '') return null
  const list = spec
    .split(',')
    .map((item) => item.trim())
    .filter((item) => item !== '')
  if (list.length === 0) throw new Error(`${variable} names no item: "${spec}"`)
  return list
}

// An item is a state name, or a prefix when it ends in `*`.
function matches(name, item) {
  return item.endsWith('*') ? name.startsWith(item.slice(0, -1)) : name === item
}

function selectStates(all, spec) {
  const list = itemsOf(spec, 'UX_STATES')
  if (list === null) return [...all]
  for (const item of list) {
    if (!all.some((state) => matches(state.name, item))) {
      throw new Error(`UX_STATES: no state is named ${item}`)
    }
  }
  return all.filter((state) => list.some((item) => matches(state.name, item)))
}

function selectBrowsers(spec) {
  const list = itemsOf(spec, 'UX_BROWSERS')
  if (list === null) return [...BROWSERS]
  for (const item of list) {
    if (!BROWSERS.includes(item)) {
      throw new Error(
        `UX_BROWSERS: unknown browser ${item}; use ${BROWSERS.join(', ')}`,
      )
    }
  }
  return BROWSERS.filter((name) => list.includes(name))
}

function selectShards(spec) {
  if (spec === undefined || spec === '') return SHARDS
  const text = spec.trim()
  if (!/^[1-9][0-9]*$/.test(text)) {
    throw new Error(`UX_SHARDS must be a whole number of at least 1, not "${spec}"`)
  }
  if (Number(text) > SHARDS_MAX) {
    throw new Error(`UX_SHARDS must be at most ${SHARDS_MAX}, not "${spec}"`)
  }
  return Number(text)
}

// Round-robin: item i goes to shard i mod k, so the sizes differ by at most one.
function deal(items, k) {
  if (!Number.isInteger(k) || k < 1) {
    throw new Error(`deal: the shards count must be at least 1, not ${k}`)
  }
  const shards = Array.from({ length: k }, () => [])
  items.forEach((item, i) => shards[i % k].push(item))
  return shards
}

module.exports = { selectStates, selectBrowsers, selectShards, deal }
