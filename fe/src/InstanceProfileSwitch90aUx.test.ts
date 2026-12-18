// Brief 90, slice 90a, criterion 90.8 (fe/briefs/90-instance-page-and-configurations.md):
// the UX check's states for the instance page's Instance profile section. The
// check itself (fe/ux/check.js, the Playwright runs) is the designer's; these
// pins read its source the way the other *Ux.test.ts files do: the two states
// exist with their steps, their probes are in the probe table, and the words
// are read through S[key]. The test names cite the criterion.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const checkJs = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'check.js'),
  'utf8',
)

/** One state of STATES, from its name to the end of its object; '' when absent. */
function stateBlock(name: string): string {
  const start = checkJs.indexOf(`name: '${name}',`)
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n  },', start))
}

/** One probe of check.js, from its declaration to its closing brace; '' when absent. */
function probeBlock(name: string): string {
  const start = checkJs.indexOf(`async function ${name}(`)
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n}\n', start))
}

function helperBlock(): string {
  const start = checkJs.indexOf('async function switchBoxesMatchSeveral(')
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n}\n', start))
}

describe('90.8: the instance page states', () => {
  test('90.8: the instance-page state keeps its heading expect, the section named by S[instance-profile-title]', () => {
    const state = stateBlock('instance-page')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toMatch(/S\['instance-profile-title'\]/)
  })

  test('90.8: the instance-profile-switch state opens the admin instance page and probes the section', () => {
    const state = stateBlock('instance-profile-switch')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("set: 'session=admin'")
    expect(state).toContain("hash: '#/instances/default'")
    expect(state).toMatch(/probe:\s*'instance-profile-switch'/)
  })

  test('90.8: the probe reads the select labelled S[instance-profile-switch-label] and its selected option text, which is default', () => {
    const probe = probeBlock('instanceProfileSwitch')
    expect(probe, 'the probe is in check.js').not.toBe('')
    expect(probe, 'the field is the labelled select').toMatch(
      /S\['instance-profile-switch-label'\]/,
    )
    expect(probe, 'the selected option text, not the value').toMatch(
      /selectedOptions\[0\][\s\S]{0,80}?textContent/,
    )
    expect(probe, 'the selected option is default').toMatch(/===?\s*'default'/)
  })

  test('90.8: the probe expects the button aria-disabled "true" and the open link to #/profiles/instance/default', () => {
    const probe = probeBlock('instanceProfileSwitch')
    expect(probe, 'the button is read by its S key').toMatch(
      /S\['instance-profile-switch'\]/,
    )
    expect(probe, 'the button is off at rest').toMatch(
      /aria-disabled[\s\S]{0,40}?'true'/,
    )
    expect(probe, 'the open link carries its S key').toMatch(
      /S\['instance-profile-open'\]/,
    )
    expect(probe, 'the open link leads to the profile page').toContain(
      '#/profiles/instance/default',
    )
  })

  test('90.8: the probe expects no p above the field that holds only a link (the name line is gone)', () => {
    const probe = probeBlock('instanceProfileSwitch')
    expect(probe, 'the section holds no p of the name line').toMatch(
      /querySelector\(\s*'p'\s*\)|querySelectorAll\(\s*'p'\s*\)|'p:has\(a\)'|section > p/,
    )
  })

  test('90.8: the probe is in the probe table under instance-profile-switch', () => {
    expect(checkJs).toMatch(
      /'instance-profile-switch':\s*instanceProfileSwitch\b/,
    )
  })

  test('90.8: the probe measures the section at 320 px for a sideways scroll (scrollWidth against clientWidth)', () => {
    const probe = probeBlock('instanceProfileSwitch')
    expect(probe).toMatch(/scrollWidth/)
    expect(probe).toMatch(/clientWidth/)
    expect(probe, 'the 320 px width is read, not the 1280 one only').toMatch(
      /width\s*===?\s*320|width\s*<=\s*320|320/,
    )
  })
})

describe('90.8: the instance-profile-switch-done state', () => {
  test('90.8: the state sets the select to coder with the prototype value setter and a bubbling change', () => {
    const state = stateBlock('instance-profile-switch-done')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("set: 'session=admin'")
    expect(state).toContain("hash: '#/instances/default'")
    expect(state).toMatch(/script:\s*\(\) =>/)
    expect(state).toMatch(
      /Object\.getOwnPropertyDescriptor\(\s*HTMLSelectElement\.prototype,\s*'value'\s*\)\.set/,
    )
    expect(state).toMatch(/set\.call\([^)]*'coder'\)/)
    expect(state).toMatch(
      /dispatchEvent\(\s*new Event\(\s*'change',\s*\{\s*bubbles:\s*true\s*\}\s*\)\s*\)/,
    )
  })

  test('90.8: the state presses the button, then waits for S[instance-profile-switched] with its {0} filled', () => {
    const state = stateBlock('instance-profile-switch-done')
    expect(state).toMatch(/click:\s*`main[^`]*S\['instance-profile-switch'\]/)
    expect(state, 'the wait reads the status text by its key').toMatch(
      /S\['instance-profile-switched'\]\?\.replace\(\s*'\{0\}'/,
    )
  })

  test('90.8: no bare S[...].replace in the state: a missing key reads undefined, not a throw', () => {
    const state = stateBlock('instance-profile-switch-done')
    expect(state).not.toMatch(/S\['[a-z0-9-]+'\]\.replace\(/)
  })

  test('90.8: the state ends with the select still on coder and the button off', () => {
    const state = stateBlock('instance-profile-switch-done')
    expect(state, 'the probe reads the select after the write').toMatch(
      /probe:\s*'instance-profile-switch-done'/,
    )
    const probe = probeBlock('instanceProfileSwitchDone')
    expect(probe, 'the probe is in check.js').not.toBe('')
    expect(probe).toMatch(/selectedOptions\[0\][\s\S]{0,80}?textContent/)
    expect(probe).toMatch(/'coder'/)
    expect(probe).toMatch(/aria-disabled[\s\S]{0,40}?'true'/)
  })

  test('90.8: the done probe is in the probe table', () => {
    expect(checkJs).toMatch(
      /'instance-profile-switch-done':\s*instanceProfileSwitchDone\b/,
    )
  })
})

describe('90.22: the instance-profile-switch-one state (a pool of one)', () => {
  test("90.22: the state 'instance-profile-switch-one' opens the admin instance page with the pool of one", () => {
    const state = stateBlock('instance-profile-switch-one')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("set: 'session=admin&pool=one'")
    expect(state).toContain("hash: '#/instances/default'")
    expect(state).toMatch(/probe:\s*'instance-profile-switch-one'/)
  })

  test('90.22: the state expects the select with one option, the button aria-disabled, the Open link, and no p above the field', () => {
    const state = stateBlock('instance-profile-switch-one')
    expect(state, 'the select expect: the labelled select, one field').toMatch(
      /\.field:has\(label:text-is\("\$\{S\['instance-profile-switch-label'\]\}"\)\)\s*select`,\s*count:\s*1,/,
    )
    expect(state, 'the button expect: aria-disabled, its key, one').toMatch(
      /button\[aria-disabled="true"\]:has-text\("\$\{S\['instance-profile-switch'\]\}"\)`,\s*count:\s*1,/,
    )
    expect(state, 'the Open link expect: its key, one').toMatch(
      /a:has-text\("\$\{S\['instance-profile-open'\]\}"\)`,\s*count:\s*1,/,
    )
    expect(state, 'no p above the field holds only a link').toMatch(
      /'main section > p:has\(> a\)'[\s\S]{0,60}?absent:\s*true/,
    )
  })

  test('90.22: the probe is in the probe table under instance-profile-switch-one', () => {
    expect(checkJs).toMatch(
      /'instance-profile-switch-one':\s*instanceProfileSwitchOne\b/,
    )
  })

  test('90.22: the probe counts one option, reads the button off, the several-profile boxes and the 320 px scroll', () => {
    const probe = probeBlock('instanceProfileSwitchOne')
    expect(probe, 'the probe is in check.js').not.toBe('')
    expect(probe, 'one option').toMatch(/options\.length\s*!==\s*1/)
    expect(probe, 'the button is off').toMatch(
      /aria-disabled[\s\S]{0,40}?'true'/,
    )
    // The boxes are compared with the several-profile page (90.29).
    expect(probe, 'the several-profile comparison').toMatch(
      /switchBoxesMatchSeveral\(/,
    )
    const helper = helperBlock()
    expect(helper, 'the helper is in check.js').not.toBe('')
    expect(helper, 'flips the pool to several profiles').toMatch(
      /\/__set\?pool=/,
    )
    expect(helper, 'one option before the flip').toMatch(
      /one\.options\s*!==\s*1/,
    )
    expect(helper, 'more than one after it').toMatch(
      /several\.options\s*<=\s*1/,
    )
    expect(helper, 'compared within 1 px').toMatch(/>\s*1\b/)
    expect(helper, 'no constant 40 px').not.toMatch(/!==\s*40\b/)
    expect(probe).toMatch(/scrollWidth/)
    expect(probe).toMatch(/clientWidth/)
  })
})
