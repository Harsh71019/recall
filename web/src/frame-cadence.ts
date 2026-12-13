// Count a change in frame cadence separately from an isolated dropped frame.
export function frameCadence(expectedMs: number, maximumGapMs: number) {
  let faster = 0
  let slower = 0

  return {
    measurementValid(gap: number) {
      if (!Number.isFinite(gap) || gap > maximumGapMs) return false
      if (gap <= 0) return true
      faster = gap < expectedMs * 0.75 ? faster + 1 : 0
      slower = gap > expectedMs * 1.25 ? slower + 1 : 0
      return faster < 30 && slower < 30
    },
    reset() {
      faster = 0
      slower = 0
    },
  }
}
