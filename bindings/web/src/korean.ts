import type { Strings } from './session.js'

/**
 * The words the form shows, in Korean. No sentence puts a particle that changes with the sound before it (은/는, 이/가,
 * 을/를) right after a value filled in.
 */
export const koreanStrings: Strings = {
  decline: '이 제안 아님',
  fromValue: '앞서 {field} {value}일 때 확정한 값',
  fromSimilar: '비슷한 기록에서 확정한 값',
  fromJudgement: '이 기록에 적은 값으로 판단 — 확정한 기록에는 답이 없습니다',
  fromWriting: '쓴 글에서 찾은 값',
  abstain: {
    off: '직접 정하는 칸입니다 — 이 서식은 여기에 제안하지 않습니다',
    'no-evidence': '아직 제안이 없습니다 — 참고할 확정 기록이 없습니다',
    unsure: '제안이 없습니다 — 확정한 기록만으로는 확실하지 않습니다',
    'not-allowed': '고를 수 있는 항목 중에는 제안이 없습니다',
    'needs-judgement': '직접 판단해 주세요 — 확정한 기록으로는 알 수 없습니다',
    'not-a-choice': '제안이 없습니다 — 받은 값이 선택지에 없습니다',
    malformed: '제안이 없습니다 — 받은 값이 이 칸에 맞지 않습니다',
    together: '함께 정하는 칸을 모두 확정할 때까지 제안하지 않습니다',
    'must-catch': '직접 확인해 주세요 — 이와 비슷한 기록에서 놓치면 안 되는 값이 확정된 적이 있습니다',
  },
  judgedNothing: '직접 판단해 주세요 — 확정한 기록에서도 따로 한 판단에서도 제안이 나오지 않았습니다',
  promise: '이런 제안은 10번 중 {right}번 맞았습니다',
  promisePrior: '{prior}에서 이런 제안은 10번 중 {right}번 맞았습니다',
}
