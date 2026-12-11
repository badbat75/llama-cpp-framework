import { Fragment } from 'react'

/** A command the user types in another program, its argument at the end
 * (brief 64, LO.8): `template` is the command's text with its {0} where the
 * argument goes. The words before it each sit in a span.command-word, which
 * never breaks inside, so a hyphen like web-listen's is no break point; the
 * plain spaces between the words are. The argument follows as plain text with
 * a <wbr> after each `:` and `]` (brief 64, LO2b): an IPv6 address breaks at
 * its group boundaries and at its port colon, an IPv4 one after its port
 * colon, a hostname has neither and never breaks; elsewhere the code's
 * overflow-wrap breaks it (an IPv6 address is longer than a 320 px line). The
 * text, its copy and what a screen reader says are the template filled with
 * the argument: a span and a wbr add no characters. */
export function CommandText({
  template,
  arg,
}: {
  /** The command's text, its {0} where the argument goes. */
  template: string
  /** The argument: the address the command names. */
  arg: string
}) {
  const words = template.split('{0}')[0].trimEnd().split(' ')
  // The argument's break points (64 LO2b): split after each `:` and `]`, the
  // split keeping the two characters so each renders and carries its wbr.
  const parts = arg.split(/([:\]])/)
  return (
    <>
      {words.map((word, i) => (
        <Fragment key={i}>
          <span className="command-word">{word}</span>{' '}
        </Fragment>
      ))}
      {parts.map((part, i) =>
        part === ':' || part === ']' ? (
          <Fragment key={i}>
            {part}
            <wbr />
          </Fragment>
        ) : (
          <Fragment key={i}>{part}</Fragment>
        ),
      )}
    </>
  )
}
