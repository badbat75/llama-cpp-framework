// The done row of a Strata prepare (fe/briefs/99-strata-prepare.md, 99.18): the
// link to the new Strata model profile and, when the prepare added it to a
// Strata instance profile (`shadow`), the line that names that configuration.
// The status sentence is the panel's own. Its own file: S8d8 (99.19) adds its
// delete offer after the links, where the marker below stands.
import type { Job } from './DownloadPanel.tsx'
import { instanceProfileModelHref, modelProfileHref } from './route.ts'
import { t } from './strings.ts'

/** Stands for the model name inside the sentence, split out to be a link. */
const LINK = '\u0001'

export default function PrepareDone({ row }: { row: Job }) {
  const at = row.shadow === null ? -1 : row.shadow.indexOf('/')
  const shadow =
    row.shadow === null || at < 0
      ? null
      : { profile: row.shadow.slice(0, at), model: row.shadow.slice(at + 1) }
  const [lead, tail] =
    shadow === null
      ? ['', '']
      : t('prepare-done-shadow', shadow.profile, LINK).split(LINK)
  return (
    <>
      <p>
        <a href={modelProfileHref(row.profile ?? '')}>
          {t('prepare-open-profile', row.name)}
        </a>
      </p>
      {shadow !== null && (
        <p>
          {lead}
          <a href={instanceProfileModelHref(shadow.profile, shadow.model)}>
            {shadow.model}
          </a>
          {tail}
        </p>
      )}
      {/* S8d8's place (99.19): the delete offer goes here, after the links. */}
    </>
  )
}
