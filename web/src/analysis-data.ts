export type Metric = { id: string; label: string; unit: string; splitSupported: boolean }
export type Cohort = {
  protocol: string; deviceId: string; refreshTier: number; validSessions: number
  interruptions: number; referenceSessions: number; metrics: Metric[]
}
export type Point = {
  session: number; day: number; value: number; fitted: number | null; adjusted: number | null; anchor: boolean
}
export type LearningAssociation = {
  state: 'baselinePending' | 'collecting' | 'insufficientVariation' | 'estimated'
  minimumDays: number
  testedDays: number
  pairedDays: number
  missingContext: number
  missingLearning: number
  estimate: {
    perThirtyMinutes: number
    interval95: [number, number]
    neweyWestSe: number
    lagDays: number
    weeks: number
    validResamples: number
    adjustedFor: string[]
    heldConstant: string[]
  } | null
}

export type ReferenceCalibration = {
  captures: number
  baselineReady: boolean
  excluded: number
  conditions: {
    caffeine: boolean
    results: {
      days: number
      minimumDays: number
      adjacentPairs: number
      dailySpread: number | null
      adjacentDifferenceSpread: number | null
      meanAdjacentDifference: number | null
      weekly: {
        status: 'passed' | 'training' | 'zeroSpread' | 'collectingHoldout' | 'failed'
        holdoutStartDay: number
        trainingPairs: number
        minimumTrainingPairs: number
        heldOutPairs: number
        minimumHeldOutPairs: number
        outside: number | null
        coverage: number | null
        falseAlertInterval95: [number, number] | null
        validatedHalfWidth: number | null
      } | null
    }
  }[]
}

export type Series = {
  reference: ReferenceCalibration
  learningAssociation: LearningAssociation
  algorithm: string
  metric: Metric
  analysis: {
    curve: {model: {kind: 'boundedExponential'; tau: number} | {kind: 'logLinear'}; residualNoise: number} | null
    plateauSession: number | null
    baseline: {center: number; standardDeviation: number; count: number; lastSession: number} | null
    anchorCount: number
    baselineEligible: number
    points: Point[]
    bursts: {startDay: number; distinctDays: number; mean: number | null}[]
    splitHalf: {pairedSessions: number; correlation: number | null; spearmanBrown: number | null}
    trend: {slopePerWeek: number; interval95: [number, number]; days: number; weeks: number} | null
    trendDays: number
  }
}

export const dayMs = 86_400_000
const dateFormatter = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', year: 'numeric', timeZone: 'UTC' })
export const formatDay = (day: number) => dateFormatter.format(day * dayMs)
export const number = (value: number) => new Intl.NumberFormat(undefined, {maximumFractionDigits: 2}).format(value)

export const estimate = (value: number) => new Intl.NumberFormat(undefined, {maximumSignificantDigits: 3}).format(value)

const protocolNames: Record<string, string> = {
  'pvt-b-v1': '3-minute vigilance',
  'pvt-10-v1': '10-minute vigilance',
  'sart-v1': 'Go/No-Go',
  'digit-span-v1': 'Digit span',
  'n-back-v1': '2-back',
}

export function cohortKey(cohort: Cohort) {
  return [cohort.protocol, cohort.deviceId, cohort.refreshTier].join('/')
}

export function cohortName(cohort: Cohort) {
  return `${protocolNames[cohort.protocol] ?? cohort.protocol} · ${cohort.refreshTier} Hz · device ${cohort.deviceId.slice(0, 8)}`
}

export function calendarBursts(bursts: Series['analysis']['bursts']) {
  if (!bursts.length) return []
  const weeks = new Map(bursts.map(burst => [burst.startDay, burst]))
  const result: Series['analysis']['bursts'] = []
  for (let day = bursts[0].startDay; day <= bursts[bursts.length - 1].startDay; day += 7) {
    result.push(weeks.get(day) ?? { startDay: day, mean: null, distinctDays: 0 })
  }
  return result
}
