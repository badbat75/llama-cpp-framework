// The sentence naming an architecture the installed llama.cpp does not know,
// shared by the model profile page (brief 116) and the configuration page (122).
import { t } from './strings.ts'

export default function ArchUnknownText({ arch }: { arch: string }) {
  const [before, after] = t('model-profile-arch-unknown', '{0}').split('{0}')
  return (
    <>
      {before}
      <span className="mono">{arch}</span>
      {after ?? ''}
    </>
  )
}
