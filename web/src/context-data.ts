import { request } from './journal'

export type ManualContext = {
  sleepMinutes: number | null
  wakeAt: string | null
  sleepQuality: 'poor' | 'fair' | 'good' | null
  learningMinutes?: number | null
  exerciseMinutes: number | null
  exerciseKind: string | null
  meditationMinutes: number | null
  caffeineMg: number | null
  caffeineBeforeTest: boolean | null
  screenHeavy: boolean | null
  note: string | null
}

type Imported = { metric: string; value: number | string; source: 'apple-health' | 'health-auto-export'; observedAt: string }
type Workout = { id: string; kind: string; durationSeconds: number; startedAt: string }

export type DayContext = {
  day: string
  timedMeditationMinutes: number | null
  manual: ManualContext | null
  revision: number
  imported: Imported[]
  workouts: Workout[]
}

export function localDay(date = new Date()) {
  return [date.getFullYear(), date.getMonth() + 1, date.getDate()].map(part => String(part).padStart(2, '0')).join('-')
}

export function contextForDay(day = localDay()) {
  return request<DayContext>('/context/' + day)
}

export function effectiveContext(context?: DayContext) {
  const values = new Map(context?.imported.map(item => [item.metric, item.value]))
  const manual = context?.manual
  const importedWake = values.get('wakeAt')
  const importedSleep = values.get('sleepMinutes')
  const exercise = values.get('exerciseMinutes')
  const mindful = values.get('mindfulMinutes')
  const workoutMinutes = context?.workouts.length
    ? context.workouts.reduce((sum, item) => sum + item.durationSeconds / 60, 0) : null
  return {
    sleepMinutes: manual?.sleepMinutes ?? (typeof importedSleep === 'number' ? importedSleep : null),
    wakeAt: manual?.wakeAt ?? (typeof importedWake === 'string' ? importedWake : null),
    exerciseKind: manual?.exerciseKind ?? [...new Set(context?.workouts.map(item => item.kind))].join(', '),
    exerciseMinutes: manual?.exerciseMinutes ?? (typeof exercise === 'number' ? exercise : workoutMinutes),
    meditationMinutes: manual?.meditationMinutes ?? (typeof mindful === 'number' ? mindful : context?.timedMeditationMinutes ?? null),
    caffeineBeforeTest: manual?.caffeineBeforeTest ?? null,
    caffeineMg: manual?.caffeineMg ?? null,
  }
}
