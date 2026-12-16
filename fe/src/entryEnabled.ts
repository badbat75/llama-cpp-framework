// The one write of a configuration's switch (brief 96, criterion 96.4): the
// route is named here and nowhere else. The route takes no revision, so the
// body is the flag only. The answer is returned whatever its status, so the
// page reads a refusal as it reads any other answer (96.9).
import { call, type Reply } from './api.ts'

export function setEntryEnabled(
  profile: string,
  entry: string,
  enabled: boolean,
): Promise<Reply> {
  return call(
    `/api/profiles/instance/${encodeURIComponent(profile)}/models/${encodeURIComponent(entry)}/enabled`,
    {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ enabled }),
    },
  )
}
