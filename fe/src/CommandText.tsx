import { Fragment } from 'react'

/** A command the user types in another program (brief 64, LO.8; 66b BW.3 and
 * BW.4): `template` is the command's text with its {N} placeholders where the
 * arguments go. The words before the first placeholder or flag each sit in a
 * span.command-word, which never breaks inside, so a hyphen like web-listen's
 * is no break point; the plain spaces between the words are. The rest of the
 * template follows as plain text, every {N} filled with its argument, and each
 * argument carries a <wbr> after its `:` and `]` (brief 64, LO2b): an IPv6
 * address breaks at its group boundaries and at its port colon, an IPv4 one
 * after its port colon, a hostname has neither and never breaks; elsewhere the
 * code's overflow-wrap breaks it (an IPv6 address is longer than a 320 px
 * line). The text, its copy and what a screen reader says are the template
 * filled with the arguments: a span and a wbr add no characters. */
export function CommandText({
  template,
  arg,
}: {
  /** The command's text, its {N} where each argument goes. */
  template: string
  /** The arguments: the address the command names (64 LO.8), or the bind and
   * the port of the moved web UI's command (66b BW.3, BW.4). */
  arg: string | string[]
}) {
  const args = Array.isArray(arg) ? arg : [arg]
  // The leading words (64 LO.8): the template's words until the first one
  // that is a placeholder or a flag (`--bind`, `--port`, 66b BW.3); each is a
  // nowrap span of its own.
  const pieces = template.split(' ')
  let cut = 0
  while (
    cut < pieces.length &&
    pieces[cut] !== '' &&
    !pieces[cut]!.startsWith('{') &&
    !pieces[cut]!.startsWith('-')
  )
    cut++
  const words = pieces.slice(0, cut)
  // The rest of the template, split into its literals and its {N} placeholders.
  const parts = pieces
    .slice(cut)
    .join(' ')
    .split(/(\{\d+\})/)
  return (
    <>
      {words.map((word, i) => (
        <Fragment key={i}>
          <span className="command-word">{word}</span>{' '}
        </Fragment>
      ))}
      {parts.map((part, i) => {
        const placeholder = /^\{(\d+)\}$/.exec(part)
        if (placeholder === null) return part === '' ? null : part
        const value = args[Number(placeholder[1])] ?? part
        // The argument's break points (64 LO2b): split after each `:` and
        // `]`, the split keeping the two characters so each renders and
        // carries its wbr.
        return value.split(/([:\]])/).map((one, j) =>
          one === ':' || one === ']' ? (
            <Fragment key={`${i}-${j}`}>
              {one}
              <wbr />
            </Fragment>
          ) : (
            <Fragment key={`${i}-${j}`}>{one}</Fragment>
          ),
        )
      })}
    </>
  )
}
