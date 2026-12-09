// Stylesheet pins read as text (brief 48 designer review, D1 to D7): the
// top-level rules of index.css, the declarations of one rule, and the
// specificity of a selector, so a test can pin the cascade's winner.

export type Rule = { selector: string; body: string; inAt: boolean }

/** Every rule of a stylesheet, comments removed; `inAt` marks a rule inside an
 *  at-rule (a @media), which applies only where the at-rule's query matches. */
export function rulesOf(source: string, inAt = false): Rule[] {
  const css = inAt ? source : source.replace(/\/\*[\s\S]*?\*\//g, '')
  const out: Rule[] = []
  let prelude = ''
  let i = 0
  while (i < css.length) {
    const c = css[i]!
    if (c === '{') {
      let depth = 1
      let j = i + 1
      while (j < css.length && depth > 0) {
        if (css[j] === '{') depth++
        else if (css[j] === '}') depth--
        j++
      }
      const body = css.slice(i + 1, j - 1)
      const selector = prelude.trim()
      if (selector.startsWith('@')) out.push(...rulesOf(body, true))
      else out.push({ selector, body, inAt })
      prelude = ''
      i = j
    } else if (c === '}' || c === ';') {
      prelude = ''
      i++
    } else {
      prelude += c
      i++
    }
  }
  return out
}

/** The selector's comma parts, each trimmed. */
export function parts(selector: string): string[] {
  return selector.split(',').map((p) => p.trim())
}

/** A declaration's value by its property (the last one of the rule wins). */
export function declOf(body: string, prop: string): string | undefined {
  let value: string | undefined
  for (const decl of body.split(';')) {
    const at = decl.indexOf(':')
    if (at < 0) continue
    if (decl.slice(0, at).trim().toLowerCase() === prop)
      value = decl.slice(at + 1).trim()
  }
  return value
}

/** The specificity of one selector as [ids, classes, elements] (the simple
 *  count: `:first-child` and attributes are classes, `::before` an element). */
export function specificity(selector: string): number[] {
  let s = selector
  let ids = 0
  let classes = 0
  let elements = 0
  s = s.replace(/::[\w-]+(\([^)]*\))?/g, () => {
    elements++
    return ' '
  })
  s = s.replace(/:[\w-]+(\([^)]*\))?/g, () => {
    classes++
    return ' '
  })
  s = s.replace(/\[[^\]]*\]/g, () => {
    classes++
    return ' '
  })
  s = s.replace(/#[\w-]+/g, () => {
    ids++
    return ' '
  })
  s = s.replace(/\.[\w-]+/g, () => {
    classes++
    return ' '
  })
  elements += s.split(/[\s>+~]+/).filter((t) => /^[a-z][\w-]*$/i.test(t)).length
  return [ids, classes, elements]
}

/** True when specificity `a` is higher than `b`. */
export function beats(a: string, b: string): boolean {
  const x = specificity(a)
  const y = specificity(b)
  for (let k = 0; k < 3; k++) {
    if (x[k]! !== y[k]!) return x[k]! > y[k]!
  }
  return false
}
