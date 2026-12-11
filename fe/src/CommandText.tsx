import { Fragment } from 'react'

/** A command the user types in another program, its argument at the end
 * (brief 64, LO.8): `template` is the command's text with its {0} where the
 * argument goes. The words before it each sit in a span.command-word, which
 * never breaks inside, so a hyphen like web-listen's is no break point; the
 * plain spaces between the words are, and the argument follows as plain
 * text, which the code's overflow-wrap breaks (an IPv6 address is longer
 * than a 320 px line). The text, its copy and what a screen reader says are
 * the template filled with the argument: a span adds no characters. */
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
  return (
    <>
      {words.map((word, i) => (
        <Fragment key={i}>
          <span className="command-word">{word}</span>
          {i === words.length - 1 ? ` ${arg}` : ' '}
        </Fragment>
      ))}
    </>
  )
}
